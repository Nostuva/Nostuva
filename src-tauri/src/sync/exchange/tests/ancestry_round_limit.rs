use std::collections::BTreeSet;

use super::ancestry::{head, reading};
use super::fixture::{settle, Peer, IO_TIMEOUT};
use crate::enrichment::persist::store_signal;
use crate::media::{Signal, SignalType};
use crate::sync::capture::{ResourceKind, ResourceRef};
use crate::sync::exchange::ancestry::BatchProof;
use crate::sync::exchange::puller::Pull;
use crate::sync::exchange::receive_plain::{decode, Prepared};
use crate::sync::exchange::PeerIdentity;
use crate::sync::protocol::{AncestorEntry, BlobKey, Frame, FrameIo, WireVersion};
use crate::sync::versions::{commit_dirty, load_bundle, load_header, local_head};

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

#[derive(Debug, Default)]
struct Trace {
    pages: usize,
    cancelled: bool,
    second_requested: bool,
    second_resolved: bool,
    rejected_active_cursor: bool,
    acked: usize,
}

#[tokio::test]
async fn the_round_cap_cancels_its_cursor_and_the_next_resource_resolves_and_is_acked() {
    let alpha = Peer::new("alpha").await;
    let beta = Peer::new("beta").await;
    alpha.add_note("ancestry-note", "First", "Base first").await;
    alpha
        .add_note("second-proof", "Second", "Base second")
        .await;
    settle(&alpha, &beta).await;
    alpha.set_body("ancestry-note", "First person edit").await;
    alpha
        .set_body("second-proof", "Intermediate second edit")
        .await;
    commit_dirty(alpha.pool(), &alpha.id).await.unwrap();
    alpha.set_body("second-proof", "Second person edit").await;
    commit_dirty(alpha.pool(), &alpha.id).await.unwrap();
    for value in 0..1025 {
        reading(&alpha, value).await;
    }
    reading(&beta, 5000).await;
    store_signal(
        beta.pool(),
        &Signal::new(
            "second-proof".into(),
            SignalType::OCR,
            "local:quota-test".into(),
            serde_json::json!({"text":"Only automatic work on beta"}),
        ),
    )
    .await
    .unwrap();
    commit_dirty(beta.pool(), &beta.id).await.unwrap();

    let first = prepared(&alpha, "ancestry-note").await;
    let second = prepared(&alpha, "second-proof").await;
    let offered_ids: BTreeSet<_> = [
        first.version_id().to_string(),
        second.version_id().to_string(),
    ]
    .into_iter()
    .collect();
    let mut parent = first.bundle.header.parents[0].clone();
    let mut first_history = Vec::new();
    let mut conn = alpha.pool().acquire().await.unwrap();
    for _ in 0..1025 {
        let header = load_header(&mut conn, &parent).await.unwrap().unwrap();
        parent = header.parents[0].clone();
        first_history.push(WireVersion::from_header(&header));
    }
    let second_header = load_header(&mut conn, &second.bundle.header.parents[0])
        .await
        .unwrap()
        .unwrap();
    let second_wire = WireVersion::from_header(&second_header);
    drop(conn);
    let before = head(&beta).await;
    let before_bytes = beta.aggregate_bytes("ancestry-note").await;
    let count = beta.count("SELECT count(*) FROM sync_versions WHERE resource_kind='memory' AND resource_id='ancestry-note'").await;

    let (client, server) = tokio::io::duplex(256 * 1024);
    let (read, write) = tokio::io::split(client);
    let (server_read, server_write) = tokio::io::split(server);
    let receiving = async {
        let mut io = FrameIo::new(read, write, IO_TIMEOUT);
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
        let result = pull
            .receive_usable(vec![first, second], &mut BatchProof::new())
            .await;
        let report = pull.report.clone();
        let usable = pull.stream_usable;
        drop(pull);
        if result.is_ok() && usable {
            io.send(&Frame::Bye).await.unwrap();
        }
        (result, report)
    };
    let serving = async {
        let mut io = FrameIo::new(server_read, server_write, IO_TIMEOUT);
        let mut trace = Trace::default();
        let mut active: Option<String> = None;
        let mut binding = None;
        loop {
            let request = match io.receive_frame().await {
                Ok(request) => request,
                Err(_) => break,
            };
            match request {
                Frame::NeedAncestry(query) if query.resource_id == "ancestry-note" => {
                    assert_eq!(query.continuation, active);
                    if let Some((roots, known)) = &binding {
                        assert_eq!((&query.roots, &query.known_ids), (roots, known));
                    } else {
                        binding = Some((query.roots.clone(), query.known_ids.clone()));
                    }
                    assert_eq!(query.roots, vec![first_history[0].version_id.clone()]);
                    let version = first_history[trace.pages].clone();
                    trace.pages += 1;
                    let token = format!("{:032x}", trace.pages);
                    active = Some(token.clone());
                    io.send(&Frame::AncestryPage {
                        entries: vec![AncestorEntry::Header { version }],
                        continuation: Some(token),
                        limited: false,
                    })
                    .await
                    .unwrap();
                }
                Frame::CancelAncestry { continuation } => {
                    assert_eq!(Some(continuation), active);
                    active = None;
                    trace.cancelled = true;
                    io.send(&Frame::AncestryCancelled).await.unwrap();
                }
                Frame::NeedAncestry(query) if query.resource_id == "second-proof" => {
                    trace.second_requested = true;
                    if active.is_some() {
                        trace.rejected_active_cursor = true;
                        io.send(&Frame::Fault {
                            code: "cursor_active".into(),
                            message: "an ancestry cursor is already active".into(),
                        })
                        .await
                        .unwrap();
                        break;
                    }
                    assert!(query.continuation.is_none());
                    assert_eq!(query.roots, vec![second_wire.version_id.clone()]);
                    trace.second_resolved = true;
                    io.send(&Frame::AncestryPage {
                        entries: vec![AncestorEntry::Header {
                            version: second_wire.clone(),
                        }],
                        continuation: None,
                        limited: false,
                    })
                    .await
                    .unwrap();
                }
                Frame::ApplyAck { entries } => {
                    let ids: BTreeSet<_> = entries
                        .iter()
                        .map(|entry| match &entry.key {
                            BlobKey::Version(id) => id.clone(),
                            _ => panic!("only current-version acks are expected"),
                        })
                        .collect();
                    assert_eq!(ids, offered_ids);
                    trace.acked += entries.len();
                    io.send(&Frame::AckRecorded {
                        recorded: entries.len() as u32,
                        refused: 0,
                    })
                    .await
                    .unwrap();
                }
                Frame::Bye => break,
                other => panic!("unexpected round-limit peer request {other:?}"),
            }
        }
        trace
    };
    let ((result, report), trace) = tokio::join!(receiving, serving);
    assert_eq!(trace.pages, 1024, "{trace:?}");
    assert!(
        trace.cancelled,
        "the round limit left a live cursor: {trace:?}; receive={result:?}"
    );
    assert!(!trace.rejected_active_cursor, "{trace:?}");
    assert!(trace.second_requested && trace.second_resolved, "{trace:?}");
    assert!(result.is_ok(), "{result:?}");
    assert!(report.is_complete(), "{report:?}");
    assert_eq!(report.conflicts, 1);
    assert_eq!(report.converged, 1);
    assert_eq!(report.acked, 2);
    assert_eq!(trace.acked, 2);
    assert_eq!(head(&beta).await.version_id, before.version_id);
    assert_eq!(beta.aggregate_bytes("ancestry-note").await, before_bytes);
    assert_eq!(beta.count("SELECT count(*) FROM sync_versions WHERE resource_kind='memory' AND resource_id='ancestry-note'").await, count + 1);
    assert_eq!(beta.open_conflicts().await, 1);
    assert_eq!(
        beta.body("second-proof").await.as_deref(),
        Some("Second person edit")
    );
    assert!(load_header(
        &mut beta.pool().acquire().await.unwrap(),
        &second_header.version_id
    )
    .await
    .unwrap()
    .is_some());
}
