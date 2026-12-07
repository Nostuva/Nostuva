use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::ancestry::{head, offline_pair, reading};
use super::fixture::{pull_between, settle, FailAt, Peer};
use crate::aggregate::{MemoryAggregateV1, Package};
use crate::enrichment::persist::store_signal;
use crate::media::{Signal, SignalType};
use crate::sync::exchange::ancestry::BatchProof;
use crate::sync::exchange::puller::Pull;
use crate::sync::exchange::receive_plain::{decode, Prepared};
use crate::sync::exchange::{FaultPoint, Faults, PeerIdentity};
use crate::sync::protocol::{Frame, FrameIo, ProtocolError};
use crate::sync::versions::{commit_dirty, load_bundle, local_head};

async fn delete_base_payload(peer: &Peer) {
    let parents = head(peer).await.parents;
    assert_eq!(parents.len(), 1);
    sqlx::query("DELETE FROM sync_version_payloads WHERE version_id = $1")
        .bind(&parents[0])
        .execute(peer.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_required_base_payload_is_fetched_and_used_without_a_new_person_conflict() {
    let (alpha, beta) = offline_pair(2).await;
    let base = head(&beta).await.parents[0].clone();
    delete_base_payload(&beta).await;
    let report = pull_between(&beta, &alpha).await.unwrap();
    assert!(report.is_complete(), "{report:?}");
    assert_eq!(report.conflicts, 0);
    assert_eq!(
        beta.body("ancestry-note").await.as_deref(),
        Some("The only person edit")
    );
    assert!(
        crate::sync::versions::load_payload(&mut beta.pool().acquire().await.unwrap(), &base)
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn an_explicitly_unavailable_required_base_keeps_both_choices_and_no_partial_proof() {
    let (alpha, beta) = offline_pair(2).await;
    let before = head(&beta).await;
    let base = before.parents[0].clone();
    delete_base_payload(&beta).await;
    sqlx::query("DELETE FROM sync_version_payloads WHERE version_id = $1")
        .bind(&base)
        .execute(alpha.pool())
        .await
        .unwrap();
    let count = beta.count("SELECT count(*) FROM sync_versions").await;
    let report = pull_between(&beta, &alpha).await.unwrap();
    assert!(report.is_complete(), "{report:?}");
    assert_eq!(report.conflicts, 1);
    assert_eq!(head(&beta).await.version_id, before.version_id);
    assert_eq!(
        beta.count("SELECT count(*) FROM sync_versions").await,
        count + 1
    );
    assert_eq!(beta.open_conflicts().await, 1);
}

#[tokio::test]
async fn large_current_heads_keep_the_non_wire_automatic_merge_without_proof_pool_charges() {
    let alpha = Peer::new("alpha").await;
    let beta = Peer::new("beta").await;
    alpha
        .add_note("ancestry-note", "Large", &"words ".repeat(180_000))
        .await;
    settle(&alpha, &beta).await;
    reading(&alpha, 1).await;
    reading(&beta, 2).await;
    let report = pull_between(&beta, &alpha).await.unwrap();
    assert!(report.is_complete(), "{report:?}");
    assert_eq!(report.conflicts, 0);
    assert_eq!(beta.open_conflicts().await, 0);
}

#[tokio::test]
async fn cancellation_after_a_proof_page_writes_no_partial_headers_or_ack() {
    let (alpha, mut beta) = offline_pair(65).await;
    let before = head(&beta).await;
    let count = beta.count("SELECT count(*) FROM sync_versions").await;
    let kill = FailAt::arm(FaultPoint::AncestryPageReceived);
    beta.with_faults(kill.clone());
    assert!(pull_between(&beta, &alpha).await.is_err());
    assert!(kill.fired());
    assert_eq!(head(&beta).await.version_id, before.version_id);
    assert_eq!(
        beta.count("SELECT count(*) FROM sync_versions").await,
        count
    );
    assert_eq!(beta.open_conflicts().await, 0);
    let offered = head(&alpha).await;
    assert_eq!(
        alpha
            .count(&format!(
                "SELECT count(*) FROM sync_peer_heads WHERE peer_device_id='beta' AND version_id='{}'",
                offered.version_id
            ))
            .await,
        0
    );
}

struct AutomaticRace {
    pool: sqlx::SqlitePool,
    device: crate::sync::versions::DeviceId,
    changes: AtomicUsize,
}

impl Faults for AutomaticRace {
    fn reached(&self, point: FaultPoint) -> Result<(), ProtocolError> {
        if point == FaultPoint::ProofPlanned {
            let index = self.changes.fetch_add(1, Ordering::SeqCst);
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(async {
                    let signal = Signal::new(
                        "ancestry-note".into(),
                        SignalType::OCR,
                        "local:race".into(),
                        serde_json::json!({"text":format!("racing analysis {index}")}),
                    );
                    store_signal(&self.pool, &signal).await.unwrap();
                    commit_dirty(&self.pool, &self.device).await.unwrap();
                })
            });
        }
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn repeated_head_changes_defer_without_conflict_and_a_later_exchange_applies() {
    let (alpha, mut beta) = offline_pair(3).await;
    let race = Arc::new(AutomaticRace {
        pool: beta.pool().clone(),
        device: beta.id.clone(),
        changes: AtomicUsize::new(0),
    });
    beta.with_faults(race.clone());
    let offered = head(&alpha).await;
    let report = pull_between(&beta, &alpha).await.unwrap();
    assert!(!report.is_complete());
    assert_eq!(race.changes.load(Ordering::SeqCst), 3);
    assert_eq!(report.conflicts, 0);
    assert_eq!(beta.open_conflicts().await, 0);
    assert_eq!(
        beta.body("ancestry-note").await.as_deref(),
        Some("Base words")
    );
    assert!(crate::sync::versions::load_header(
        &mut beta.pool().acquire().await.unwrap(),
        &offered.version_id
    )
    .await
    .unwrap()
    .is_none());
    beta.without_faults();
    let retry = pull_between(&beta, &alpha).await.unwrap();
    assert!(retry.is_complete(), "{retry:?}");
    assert_eq!(retry.conflicts, 0);
    assert_eq!(
        beta.body("ancestry-note").await.as_deref(),
        Some("The only person edit")
    );
}

async fn prepared(peer: &Peer, id: &str) -> Prepared {
    let resource =
        crate::sync::capture::ResourceRef::new(crate::sync::capture::ResourceKind::Memory, id);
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
async fn proof_deadline_defers_the_slow_resource_and_commits_ready_items_without_using_the_broken_stream(
) {
    let (alpha, beta) = offline_pair(2).await;
    alpha
        .add_note("unrelated", "Other", "Should not be partly applied")
        .await;
    commit_dirty(alpha.pool(), &alpha.id).await.unwrap();
    let items = vec![
        prepared(&alpha, "unrelated").await,
        prepared(&alpha, "ancestry-note").await,
    ];
    let before = beta.count("SELECT count(*) FROM sync_versions").await;
    let current = head(&beta).await;
    let (client, server) = tokio::io::duplex(1024);
    let (read, write) = tokio::io::split(client);
    let (mut server_read, mut server_write) = tokio::io::split(server);
    let receiving = async {
        let mut io = FrameIo::new(read, write, Duration::from_secs(2));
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
        proof.deadline = tokio::time::Instant::now() + Duration::from_millis(100);
        let outcome = pull.receive_usable(items, &mut proof).await;
        assert!(outcome.is_ok(), "{outcome:?}");
        assert!(!pull.report.is_complete());
        assert!(pull.report.stream_interrupted);
        assert!(pull.report.changed_local_data());
        assert_eq!(pull.report.inserted, 1);
        assert_eq!(pull.report.conflicts, 0);
        assert_eq!(pull.report.acked, 0);
        drop(pull);
        drop(io);
    };
    let stalling = async {
        let mut io = FrameIo::new(&mut server_read, &mut server_write, Duration::from_secs(2));
        assert!(matches!(
            io.receive_frame().await.unwrap(),
            Frame::NeedAncestry(_)
        ));
        drop(io);
        server_write.write_all(&100u32.to_be_bytes()).await.unwrap();
        server_write.write_all(&10u32.to_be_bytes()).await.unwrap();
        server_write.write_all(b"{").await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut trailing = Vec::new();
        server_read.read_to_end(&mut trailing).await.unwrap();
        assert!(
            trailing.is_empty(),
            "no request, cancel or ack may follow the interrupted frame"
        );
    };
    tokio::join!(receiving, stalling);
    assert_eq!(
        beta.count("SELECT count(*) FROM sync_versions").await,
        before + 1
    );
    assert_eq!(head(&beta).await.version_id, current.version_id);
    assert_eq!(
        beta.body("unrelated").await.as_deref(),
        Some("Should not be partly applied")
    );
    assert_eq!(beta.open_conflicts().await, 0);
    let saved_count = beta.count("SELECT count(*) FROM sync_versions").await;
    let saved = local_head(
        &mut beta.pool().acquire().await.unwrap(),
        &crate::sync::capture::ResourceRef::new(
            crate::sync::capture::ResourceKind::Memory,
            "unrelated",
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let reack = pull_between(&beta, &alpha).await.unwrap();
    assert!(!reack.is_complete());
    assert_eq!(reack.ancestry_pages, 0);
    assert!(reack.already_known >= 1);
    assert!(reack.acked >= 1);
    assert_eq!(
        beta.count("SELECT count(*) FROM sync_versions").await,
        saved_count
    );
    let again = local_head(&mut beta.pool().acquire().await.unwrap(), &saved.resource)
        .await
        .unwrap()
        .unwrap();
    assert!(again.same_version_as(&saved));
    assert_eq!(beta.open_conflicts().await, 0);
    alpha
        .add_note("ordinary-next-cycle", "Next", "Progress during backoff")
        .await;
    let next = pull_between(&beta, &alpha).await.unwrap();
    assert!(!next.is_complete());
    assert_eq!(next.ancestry_pages, 0);
    assert_eq!(
        beta.body("ordinary-next-cycle").await.as_deref(),
        Some("Progress during backoff")
    );
    reading(&alpha, 900).await;
    let new_head = pull_between(&beta, &alpha).await.unwrap();
    assert!(new_head.is_complete(), "{new_head:?}");
    assert!(new_head.ancestry_pages > 0);
    assert_eq!(new_head.conflicts, 0);
    assert_eq!(
        beta.body("ancestry-note").await.as_deref(),
        Some("The only person edit")
    );
}

#[tokio::test]
async fn person_projection_preserves_signed_zero_equality() {
    let peer = Peer::new("alpha").await;
    peer.add_note("ancestry-note", "Words", "Words").await;
    let bytes = peer.aggregate_bytes("ancestry-note").await.unwrap();
    let mut aggregate = MemoryAggregateV1::decode(&bytes).unwrap();
    aggregate.signals.push(crate::aggregate::SignalRecord {
        id: "future-person-signal".into(),
        signal_type: "future_person_signal".into(),
        producer: "future:test".into(),
        confidence: Some(-0.0),
        data_json: "{}".into(),
        version: None,
        created_at: 1,
        colors: vec![crate::aggregate::ColorRecord {
            lab_l: 0,
            lab_a: 0,
            lab_b: 0,
            weight: -0.0,
            hex_color: None,
        }],
    });
    aggregate
        .space_memberships
        .push(crate::aggregate::SpaceMembershipRecord {
            space_id: "custom".into(),
            position: None,
            added_at: 1,
        });
    aggregate
        .space_layouts
        .push(crate::aggregate::SpaceLayoutRecord {
            space_id: "custom".into(),
            x: -0.0,
            y: -0.0,
            is_pinned: false,
            updated_at: 1,
        });
    let negative = aggregate.encode().unwrap();
    let signal = aggregate.signals.last_mut().unwrap();
    signal.confidence = Some(0.0);
    signal.colors[0].weight = 0.0;
    let layout = aggregate.space_layouts.last_mut().unwrap();
    layout.x = 0.0;
    layout.y = 0.0;
    let positive = aggregate.encode().unwrap();
    assert_eq!(
        MemoryAggregateV1::decode(&negative).unwrap(),
        MemoryAggregateV1::decode(&positive).unwrap()
    );
    assert_eq!(
        crate::sync::versions::automatic::projection(&negative).unwrap(),
        crate::sync::versions::automatic::projection(&positive).unwrap()
    );
}

struct SealBeforeBundle {
    pool: sqlx::SqlitePool,
}

impl Faults for SealBeforeBundle {
    fn reached(&self, point: FaultPoint) -> Result<(), ProtocolError> {
        if point == FaultPoint::VersionsRequested {
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(async {
                    crate::vault_locks::remember_sealed(
                        &mut self.pool.acquire().await.unwrap(),
                        "memory",
                        &["ancestry-note".into()],
                    )
                    .await
                    .unwrap();
                })
            });
        }
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plain_bundle_that_becomes_sealed_after_its_manifest_is_unavailable_without_a_conflict() {
    let (mut alpha, beta) = offline_pair(1).await;
    let previous = head(&beta).await;
    alpha.with_faults(Arc::new(SealBeforeBundle {
        pool: alpha.pool().clone(),
    }));
    let report = pull_between(&beta, &alpha).await.unwrap();
    assert!(!report.is_complete());
    assert_eq!(report.conflicts, 0);
    assert_eq!(report.ancestry_pages, 0);
    assert_eq!(head(&beta).await.version_id, previous.version_id);
    assert_eq!(beta.open_conflicts().await, 0);
    assert!(crate::sync::versions::load_header(
        &mut beta.pool().acquire().await.unwrap(),
        &head(&alpha).await.version_id
    )
    .await
    .unwrap()
    .is_none());
}

#[tokio::test]
async fn one_resource_whose_proof_decode_cannot_fit_the_pool_conflicts_without_partial_history() {
    let alpha = Peer::new("alpha").await;
    let beta = Peer::new("beta").await;
    alpha
        .add_note("ancestry-note", "Large base", &"x".repeat(4 * 1024 * 1024))
        .await;
    settle(&alpha, &beta).await;
    alpha
        .set_body("ancestry-note", "The only person edit")
        .await;
    commit_dirty(alpha.pool(), &alpha.id).await.unwrap();
    reading(&beta, 1).await;
    let previous = head(&beta).await;
    delete_base_payload(&beta).await;
    let count = beta.count("SELECT count(*) FROM sync_versions").await;
    let report = pull_between(&beta, &alpha).await.unwrap();
    assert!(report.is_complete(), "{report:?}");
    assert_eq!(report.conflicts, 1);
    assert!(!report.stream_interrupted);
    assert_eq!(head(&beta).await.version_id, previous.version_id);
    assert_eq!(
        beta.count("SELECT count(*) FROM sync_versions").await,
        count + 1
    );
    assert_eq!(beta.open_conflicts().await, 1);
    assert_eq!(report.ancestry_payloads, 0);
}
