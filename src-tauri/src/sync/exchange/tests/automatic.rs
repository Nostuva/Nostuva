use super::fixture::*;
use crate::automatic_spaces::{engine, query::SpaceQuery};
use crate::commands::spaces::automatic::{hand_edit, save, update, HandEdit};
use crate::search::blocks::Block;
use crate::sync::exchange::{
    provider::{check_hello, local_hello},
    pull, serve, PeerIdentity,
};
use crate::sync::protocol::{Frame, FrameIo, ProtocolError};

#[tokio::test]
async fn only_query_and_hand_edits_sync_computed_membership_is_device_local() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    for (id, title) in [("match", "coast"), ("hand", "inland"), ("removed", "coast")] {
        a.add_note(id, title, "body").await;
    }
    let query = SpaceQuery {
        blocks: vec![Block::word("coast")],
        ..SpaceQuery::default()
    };
    let (id, _) = save(a.pool(), Some("Coast".into()), query.clone())
        .await
        .unwrap();
    hand_edit(a.pool(), &id, &["hand".into()], HandEdit::Add)
        .await
        .unwrap();
    hand_edit(a.pool(), &id, &["removed".into()], HandEdit::Remove)
        .await
        .unwrap();
    settle(&a, &b).await;
    let bytes = a.aggregate_bytes("match").await;
    let dirty_before = a.dirty_count().await;
    engine::recompute_space(a.pool(), &id, None).await.unwrap();
    assert_eq!(a.dirty_count().await, dirty_before);
    assert_eq!(a.aggregate_bytes("match").await, bytes);
    settle(&a, &b).await;
    let computed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM automatic_space_matches")
        .fetch_one(b.pool())
        .await
        .unwrap();
    assert_eq!(computed, 0);
    assert_eq!(
        engine::members(b.pool(), &id)
            .await
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        ["hand"]
    );
    engine::recompute_space(b.pool(), &id, None).await.unwrap();
    assert_eq!(
        engine::members(b.pool(), &id)
            .await
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        ["hand", "match"]
    );
    let saved = engine::load(b.pool(), &id).await.unwrap();
    assert!(saved.automatic);
    assert!(crate::automatic_spaces::tests::removed(b.pool(), &id, "removed").await);
    update(
        b.pool(),
        &id,
        SpaceQuery {
            blocks: vec![Block::word("absent")],
            ..query
        },
    )
    .await
    .unwrap();
    settle(&a, &b).await;
    engine::recompute_space(a.pool(), &id, None).await.unwrap();
    assert_eq!(
        engine::members(a.pool(), &id)
            .await
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        ["hand"]
    );
    assert!(crate::automatic_spaces::tests::removed(a.pool(), &id, "removed").await);
}

#[tokio::test]
async fn older_peers_are_refused_on_pull_and_serve_before_automatic_space_data() {
    let new = Peer::new("device-a").await;
    let old = Peer::new("device-b").await;
    let identity = PeerIdentity {
        device: old.id.clone(),
    };
    let mut hello = local_hello(&old.ctx).await;
    hello.automatic_spaces = false;
    let json = serde_json::to_value(&hello).unwrap();
    assert!(json.get("automatic_spaces").is_none());
    let hello = serde_json::from_value(json).unwrap();
    check_hello(&new.ctx, &identity, &hello).await.unwrap();
    let (id, _) = save(
        new.pool(),
        Some("Coast".into()),
        SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..SpaceQuery::default()
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        check_hello(&new.ctx, &identity, &hello).await,
        Err(ProtocolError::Unsupported(_))
    ));
    let (client, server) = tokio::io::duplex(1024 * 1024);
    let (reader, writer) = tokio::io::split(client);
    let (server_reader, server_writer) = tokio::io::split(server);
    let serving = async {
        let mut io = FrameIo::new(server_reader, server_writer, IO_TIMEOUT);
        assert!(matches!(
            serve(&new.ctx, &identity, &mut io).await,
            Err(ProtocolError::Unsupported(_))
        ));
    };
    let reading = async {
        let mut io = FrameIo::new(reader, writer, IO_TIMEOUT);
        io.send(&Frame::Hello(hello.clone())).await.unwrap();
        let Frame::Fault { message, .. } = io.receive_frame().await.unwrap() else {
            panic!("data before refusal")
        };
        assert!(message.contains("Update the other device"));
    };
    tokio::join!(serving, reading);
    let (client, server) = tokio::io::duplex(1024 * 1024);
    let (reader, writer) = tokio::io::split(client);
    let (server_reader, server_writer) = tokio::io::split(server);
    let pulling = async {
        let mut io = FrameIo::new(reader, writer, IO_TIMEOUT);
        assert!(matches!(
            pull(&new.ctx, &identity, &mut io).await,
            Err(ProtocolError::Unsupported(_))
        ));
    };
    let old_serving = async {
        let mut io = FrameIo::new(server_reader, server_writer, IO_TIMEOUT);
        assert!(matches!(io.receive_frame().await.unwrap(), Frame::Hello(_)));
        io.send(&Frame::Hello(hello.clone())).await.unwrap();
        assert!(io.receive_frame().await.is_err());
    };
    tokio::join!(pulling, old_serving);
    new.exec(&format!("DELETE FROM spaces WHERE id = '{id}'"))
        .await;
    check_hello(&new.ctx, &identity, &hello).await.unwrap();
}

#[tokio::test]
async fn concurrent_removals_of_different_memories_both_survive_sync() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("first", "coast", "body").await;
    a.add_note("second", "coast", "body").await;
    let (id, _) = save(
        a.pool(),
        Some("Coast".into()),
        SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..SpaceQuery::default()
        },
    )
    .await
    .unwrap();
    settle(&a, &b).await;
    hand_edit(a.pool(), &id, &["first".into()], HandEdit::Remove)
        .await
        .unwrap();
    hand_edit(b.pool(), &id, &["second".into()], HandEdit::Remove)
        .await
        .unwrap();
    settle(&a, &b).await;
    for peer in [&a, &b] {
        engine::recompute_space(peer.pool(), &id, None)
            .await
            .unwrap();
        assert!(crate::automatic_spaces::tests::removed(peer.pool(), &id, "first").await);
        assert!(crate::automatic_spaces::tests::removed(peer.pool(), &id, "second").await);
        assert!(engine::members(peer.pool(), &id).await.unwrap().is_empty());
        assert_eq!(peer.open_conflicts().await, 0);
    }
}

#[tokio::test]
async fn a_query_edit_racing_a_hand_removal_keeps_both_changes() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("removed", "coast mountain", "body").await;
    a.add_note("joined", "mountain", "body").await;
    let (id, _) = save(
        a.pool(),
        Some("Coast".into()),
        SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..SpaceQuery::default()
        },
    )
    .await
    .unwrap();
    settle(&a, &b).await;
    hand_edit(a.pool(), &id, &["removed".into()], HandEdit::Remove)
        .await
        .unwrap();
    update(
        b.pool(),
        &id,
        SpaceQuery {
            blocks: vec![Block::word("mountain")],
            ..SpaceQuery::default()
        },
    )
    .await
    .unwrap();
    settle(&a, &b).await;
    for peer in [&a, &b] {
        engine::recompute_space(peer.pool(), &id, None)
            .await
            .unwrap();
        assert_eq!(
            engine::load(peer.pool(), &id).await.unwrap().query.blocks,
            [Block::word("mountain")]
        );
        assert!(crate::automatic_spaces::tests::removed(peer.pool(), &id, "removed").await);
        assert_eq!(
            engine::members(peer.pool(), &id)
                .await
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["joined"]
        );
        assert_eq!(peer.open_conflicts().await, 0);
    }
}

#[tokio::test]
async fn review_a_retained_removal_conflict_refuses_older_peers_after_space_deletion() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "coast", "original").await;
    let (space, _) = save(
        a.pool(),
        Some("Coast".into()),
        SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    settle(&a, &b).await;
    hand_edit(a.pool(), &space, &["shared".into()], HandEdit::Remove)
        .await
        .unwrap();
    b.set_body("shared", "changed elsewhere").await;
    settle(&a, &b).await;
    assert_eq!(b.open_conflicts().await, 1);
    b.exec(&format!("DELETE FROM spaces WHERE id = '{space}'"))
        .await;
    assert_eq!(
        b.count("SELECT COUNT(*) FROM space_memory_removals").await,
        0
    );
    let old = Peer::new("device-old").await;
    let mut hello = local_hello(&old.ctx).await;
    hello.automatic_spaces = false;
    assert!(matches!(
        check_hello(
            &b.ctx,
            &PeerIdentity {
                device: old.id.clone()
            },
            &hello
        )
        .await,
        Err(ProtocolError::Unsupported(_))
    ));
}

#[tokio::test]
async fn captured_link_payload_and_hand_removal_sync_together_without_local_jobs_or_matches() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let link = crate::links::store::create(
        a.pool(),
        crate::links::model::CreateLinkInput {
            url: "https://example.com/page".into(),
            request_id: Some("only-on-a".into()),
            space_id: None,
        },
    )
    .await
    .unwrap();
    let details = crate::links::model::LinkDetails {
        readable_text: "A coast inside captured page text".into(),
        ..Default::default()
    };
    sqlx::query("UPDATE memories SET payload_json = ? WHERE id = ?")
        .bind(serde_json::to_string(&details).unwrap())
        .bind(&link.memory_id)
        .execute(a.pool())
        .await
        .unwrap();
    let (space, _) = save(
        a.pool(),
        Some("Coast".into()),
        SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    engine::recompute_space(a.pool(), &space, None)
        .await
        .unwrap();
    hand_edit(
        a.pool(),
        &space,
        &[link.memory_id.clone()],
        HandEdit::Remove,
    )
    .await
    .unwrap();
    settle(&a, &b).await;
    assert_eq!(
        a.aggregate_bytes(&link.memory_id).await,
        b.aggregate_bytes(&link.memory_id).await
    );
    let received = crate::links::store::get(b.pool(), &link.memory_id)
        .await
        .unwrap();
    assert_eq!(received.details, details);
    for table in [
        "automatic_space_matches",
        "link_capture_jobs",
        "link_creation_receipts",
    ] {
        assert_eq!(
            sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM {table}"))
                .fetch_one(b.pool())
                .await
                .unwrap(),
            0,
            "{table}"
        );
    }
    engine::recompute_space(b.pool(), &space, None)
        .await
        .unwrap();
    assert!(!engine::members(b.pool(), &space)
        .await
        .unwrap()
        .contains(&link.memory_id));
    hand_edit(
        b.pool(),
        &space,
        &[link.memory_id.clone()],
        HandEdit::Restore,
    )
    .await
    .unwrap();
    assert!(engine::members(b.pool(), &space)
        .await
        .unwrap()
        .contains(&link.memory_id));
    settle(&a, &b).await;
    assert_eq!(
        a.aggregate_bytes(&link.memory_id).await,
        b.aggregate_bytes(&link.memory_id).await
    );
}

async fn protect_automatic_peer(peer: &Peer) -> String {
    let (id, _) = save(
        peer.pool(),
        Some("Private coast".into()),
        SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    engine::recompute_space(peer.pool(), &id, None)
        .await
        .unwrap();
    let dirs = crate::commands::spaces::protect::Dirs {
        attachments: peer.attachments(),
        opened_copies: None,
    };
    crate::commands::spaces::protect::protect_space(
        peer.pool(),
        &dirs,
        crate::commands::spaces::protect::ProtectRequest {
            space_id: id,
            password: "private test password".into(),
            device: peer.id.clone(),
            kdf: crate::commands::spaces::protect::tests::fixture::cheap_kdf(),
        },
    )
    .await
    .unwrap()
    .vault_space_id
}

#[tokio::test]
async fn concurrent_protected_automatic_opens_converge_without_duplicate_or_lost_members() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("initial", "coast initial", "body").await;
    let vault = protect_automatic_peer(&a).await;
    a.add_note("shared", "coast shared match", "body").await;
    settle(&a, &b).await;
    let a_sessions = crate::vault_session::Sessions::default();
    let b_sessions = crate::vault_session::Sessions::default();
    for (peer, sessions) in [(&a, &a_sessions), (&b, &b_sessions)] {
        crate::vault_session::unlock_space(sessions, peer.pool(), &vault, "private test password")
            .await
            .unwrap();
        assert_eq!(
            peer.count("SELECT COUNT(*) FROM vault_format_requirements")
                .await,
            1
        );
    }
    a.add_note("only-a", "coast offline A", "body").await;
    b.add_note("only-b", "coast offline B", "body").await;
    let a_dirs = crate::commands::spaces::protect::Dirs {
        attachments: a.attachments(),
        opened_copies: None,
    };
    let b_dirs = crate::commands::spaces::protect::Dirs {
        attachments: b.attachments(),
        opened_copies: None,
    };
    let a_ctx = crate::vault_write::WriteContext {
        pool: a.pool(),
        dirs: &a_dirs,
        device: &a.id,
    };
    let b_ctx = crate::vault_write::WriteContext {
        pool: b.pool(),
        dirs: &b_dirs,
        device: &b.id,
    };
    let (left, right) = tokio::join!(
        crate::automatic_spaces::protected::open_space(&a_ctx, &a_sessions, &vault, None, None),
        crate::automatic_spaces::protected::open_space(&b_ctx, &b_sessions, &vault, None, None),
    );
    assert!(left.unwrap().joined.contains(&"shared".into()));
    assert!(right.unwrap().joined.contains(&"shared".into()));
    settle(&a, &b).await;
    for (peer, sessions) in [(&a, &a_sessions), (&b, &b_sessions)] {
        sessions.release_all();
        let session = crate::vault_session::unlock_space(
            sessions,
            peer.pool(),
            &vault,
            "private test password",
        )
        .await
        .unwrap();
        let ids: std::collections::BTreeSet<_> = session
            .projection
            .list()
            .map(|memory| memory.aggregate.memory.id.as_str())
            .collect();
        assert_eq!(
            ids,
            ["initial", "only-a", "only-b", "shared"]
                .into_iter()
                .collect()
        );
        assert!(!session.projection.get("shared").unwrap().conflicted);
        assert_eq!(peer.count("SELECT COUNT(*) FROM memories").await, 0);
        let profile = {
            let mut conn = peer.pool().acquire().await.unwrap();
            crate::vault_session::latest_profile(&mut conn, &session.key())
                .await
                .unwrap()
        };
        assert!(profile.private_membership.is_some());
    }
    let left = crate::vault_write::move_out_to_library(
        &a_ctx,
        &a_sessions,
        &vault,
        None,
        &["only-a".into()],
    )
    .await
    .unwrap()
    .moved[0]
        .1
        .clone();
    let right = crate::vault_write::move_out_to_library(
        &b_ctx,
        &b_sessions,
        &vault,
        None,
        &["only-b".into()],
    )
    .await
    .unwrap()
    .moved[0]
        .1
        .clone();
    settle(&a, &b).await;
    for (peer, sessions, ctx) in [(&a, &a_sessions, &a_ctx), (&b, &b_sessions, &b_ctx)] {
        sessions.release_all();
        crate::vault_session::unlock_space(sessions, peer.pool(), &vault, "private test password")
            .await
            .unwrap();
        let result =
            crate::automatic_spaces::protected::open_space(ctx, sessions, &vault, None, None)
                .await
                .unwrap();
        assert!(result.joined.is_empty());
        let session = sessions.get(&vault, None).unwrap();
        let ids: std::collections::BTreeSet<_> = session
            .projection
            .list()
            .map(|memory| memory.aggregate.memory.id.as_str())
            .collect();
        assert_eq!(ids, ["initial", "shared"].into_iter().collect());
        let mut conn = peer.pool().acquire().await.unwrap();
        let profile = crate::vault_session::latest_profile(&mut conn, &session.key())
            .await
            .unwrap();
        let state = profile.private_membership.unwrap();
        assert!(state.blocks(&left));
        assert!(state.blocks(&right));
    }
}

#[tokio::test]
async fn locked_receivers_refuse_older_peers_after_receiving_private_membership() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let mut old = local_hello(&b.ctx).await;
    old.protected_automatic_spaces = false;
    let b_identity = PeerIdentity {
        device: b.id.clone(),
    };
    check_hello(&a.ctx, &b_identity, &old).await.unwrap();
    a.add_note("member", "coast", "body").await;
    protect_automatic_peer(&a).await;
    assert!(matches!(
        check_hello(&a.ctx, &b_identity, &old).await,
        Err(ProtocolError::Unsupported(_))
    ));
    settle(&a, &b).await;
    let mut old = local_hello(&a.ctx).await;
    old.protected_automatic_spaces = false;
    assert!(matches!(
        check_hello(
            &b.ctx,
            &PeerIdentity {
                device: a.id.clone()
            },
            &old
        )
        .await,
        Err(ProtocolError::Unsupported(_))
    ));
}

fn review_ctx<'a>(
    peer: &'a Peer,
    dirs: &'a crate::commands::spaces::protect::Dirs,
) -> crate::vault_write::WriteContext<'a> {
    crate::vault_write::WriteContext {
        pool: peer.pool(),
        dirs,
        device: &peer.id,
    }
}

fn review_dirs(peer: &Peer) -> crate::commands::spaces::protect::Dirs {
    crate::commands::spaces::protect::Dirs {
        attachments: peer.attachments(),
        opened_copies: None,
    }
}

#[tokio::test]
async fn review_hand_removal_survives_a_pull_cut_between_plain_and_vault() {
    let a = Peer::new("device-a").await;
    let mut b = Peer::new("device-b").await;
    a.add_note("member", "coast member", "body").await;
    let vault = protect_automatic_peer(&a).await;
    settle(&a, &b).await;
    let c = Peer::new("device-c").await;
    settle(&a, &c).await;
    let a_sessions = crate::vault_session::Sessions::default();
    let b_sessions = crate::vault_session::Sessions::default();
    let a_dirs = review_dirs(&a);
    let b_dirs = review_dirs(&b);
    crate::vault_session::unlock_space(&a_sessions, a.pool(), &vault, "private test password")
        .await
        .unwrap();
    let fresh = crate::vault_write::move_out_to_library(
        &review_ctx(&a, &a_dirs),
        &a_sessions,
        &vault,
        None,
        &["member".into()],
    )
    .await
    .unwrap()
    .moved[0]
        .1
        .clone();
    let cut = FailAt::arm(crate::sync::exchange::FaultPoint::AfterCommit);
    b.with_faults(cut.clone());
    assert!(pull_between(&b, &a).await.is_err());
    assert!(cut.fired());
    b.without_faults();
    assert_eq!(
        b.count(&format!(
            "SELECT COUNT(*) FROM memories WHERE id = '{fresh}'"
        ))
        .await,
        0,
        "the vault phase lands first, so the plain copy waits for the next pull"
    );
    pull_between(&c, &b).await.unwrap();
    assert_eq!(
        c.count(&format!(
            "SELECT COUNT(*) FROM memories WHERE id = '{fresh}'"
        ))
        .await,
        0,
        "an interrupted receiver must not relay the plain copy ahead of its private removal"
    );
    crate::vault_session::unlock_space(&b_sessions, b.pool(), &vault, "private test password")
        .await
        .unwrap();
    let opened = crate::automatic_spaces::protected::open_space(
        &review_ctx(&b, &b_dirs),
        &b_sessions,
        &vault,
        None,
        None,
    )
    .await
    .unwrap();
    settle(&a, &b).await;
    pull_between(&c, &b).await.unwrap();
    assert_eq!(
        c.count(&format!(
            "SELECT COUNT(*) FROM memories WHERE id = '{fresh}'"
        ))
        .await,
        1
    );
    let c_sessions = crate::vault_session::Sessions::default();
    crate::vault_session::unlock_space(&c_sessions, c.pool(), &vault, "private test password")
        .await
        .unwrap();
    let c_dirs = review_dirs(&c);
    let c_opened = crate::automatic_spaces::protected::open_space(
        &review_ctx(&c, &c_dirs),
        &c_sessions,
        &vault,
        None,
        None,
    )
    .await
    .unwrap();
    assert!(!c_opened.joined.contains(&fresh));
    a_sessions.release_all();
    let session =
        crate::vault_session::unlock_space(&a_sessions, a.pool(), &vault, "private test password")
            .await
            .unwrap();
    let members: std::collections::BTreeSet<_> = session
        .projection
        .list()
        .map(|memory| memory.aggregate.memory.id.clone())
        .collect();
    assert!(
        !opened.joined.contains(&fresh) && !members.contains(&fresh),
        "hand-removed copy {fresh} was sealed back in: joined={:?} members={members:?}",
        opened.joined
    );
}

#[tokio::test]
async fn review_concurrent_opens_of_a_photo_converge() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("initial", "coast initial", "body").await;
    let vault = protect_automatic_peer(&a).await;
    a.add_note("photo", "coast photo", "body").await;
    a.add_file("photo", b"photo bytes for review", true).await;
    settle(&a, &b).await;
    let a_sessions = crate::vault_session::Sessions::default();
    let b_sessions = crate::vault_session::Sessions::default();
    let a_dirs = review_dirs(&a);
    let b_dirs = review_dirs(&b);
    for (peer, sessions) in [(&a, &a_sessions), (&b, &b_sessions)] {
        crate::vault_session::unlock_space(sessions, peer.pool(), &vault, "private test password")
            .await
            .unwrap();
    }
    let a_ctx = review_ctx(&a, &a_dirs);
    let b_ctx = review_ctx(&b, &b_dirs);
    let (left, right) = tokio::join!(
        crate::automatic_spaces::protected::open_space(&a_ctx, &a_sessions, &vault, None, None),
        crate::automatic_spaces::protected::open_space(&b_ctx, &b_sessions, &vault, None, None),
    );
    assert!(left.unwrap().joined.contains(&"photo".into()));
    assert!(right.unwrap().joined.contains(&"photo".into()));
    settle(&a, &b).await;
    for (peer, sessions) in [(&a, &a_sessions), (&b, &b_sessions)] {
        sessions.release_all();
        let session = crate::vault_session::unlock_space(
            sessions,
            peer.pool(),
            &vault,
            "private test password",
        )
        .await
        .unwrap();
        assert!(
            !session.projection.get("photo").unwrap().conflicted,
            "{} sees the photo conflicted",
            peer.name
        );
    }
}

#[tokio::test]
async fn excluded_conflicts_block_protection_until_resolved_and_their_plain_history_is_erased() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("member", "coast member", "body").await;
    a.add_note("excluded", "Coastal memory needing a choice", "coast body")
        .await;
    let (space, _) = save(
        a.pool(),
        Some("Private coast".into()),
        SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    engine::recompute_space(a.pool(), &space, None)
        .await
        .unwrap();
    hand_edit(a.pool(), &space, &["excluded".into()], HandEdit::Remove)
        .await
        .unwrap();
    settle(&a, &b).await;
    a.set_body("excluded", "coast A edit").await;
    b.set_body("excluded", "coast B edit").await;
    settle(&a, &b).await;
    let history = a.count("SELECT COUNT(*) FROM sync_versions").await;
    let bytes = a.aggregate_bytes("excluded").await;
    let request = || crate::commands::spaces::protect::ProtectRequest {
        space_id: space.clone(),
        password: "private test password".into(),
        device: a.id.clone(),
        kdf: crate::commands::spaces::protect::tests::fixture::cheap_kdf(),
    };
    let dirs = review_dirs(&a);
    let result = crate::commands::spaces::protect::protect_space(a.pool(), &dirs, request()).await;
    let error = result.unwrap_err();
    assert!(error
        .to_string()
        .contains("Coastal memory needing a choice"));
    let crate::commands::spaces::protect::ProtectError::Conflicts(conflicts) = error else {
        panic!("Expected a conflict refusal");
    };
    assert_eq!(conflicts[0].memory_id, "excluded");
    assert_eq!(a.count("SELECT COUNT(*) FROM sync_versions").await, history);
    assert_eq!(a.aggregate_bytes("excluded").await, bytes);
    assert_eq!(a.count("SELECT COUNT(*) FROM vault_spaces").await, 0);
    assert_eq!(a.count("SELECT COUNT(*) FROM spaces").await, 1);
    assert_eq!(a.open_conflicts().await, 1);
    let conflict = {
        let mut conn = a.pool().acquire().await.unwrap();
        crate::sync::versions::open_conflicts(&mut conn)
            .await
            .unwrap()
            .remove(0)
    };
    crate::sync::resolution::resolve_plain(
        a.pool(),
        &a.id,
        crate::sync::resolution::Pick {
            conflict_id: &conflict.conflict_id,
            expected_local: &conflict.local_version_id,
            expected_remote: &conflict.remote_version_id,
            choice: crate::sync::resolution::Choice::Mine,
        },
    )
    .await
    .unwrap();
    crate::commands::spaces::protect::protect_space(a.pool(), &dirs, request())
        .await
        .unwrap();
    crate::sync::versions::commit_dirty(a.pool(), &a.id)
        .await
        .unwrap();
    let payloads: Vec<Vec<u8>> = sqlx::query_scalar("SELECT payload FROM sync_version_payloads")
        .fetch_all(a.pool())
        .await
        .unwrap();
    assert!(payloads.iter().all(|payload| !payload
        .windows(space.len())
        .any(|window| window == space.as_bytes())));
    assert_eq!(
        a.count("SELECT COUNT(*) FROM memories WHERE id = 'excluded'")
            .await,
        1
    );
    assert_eq!(a.open_conflicts().await, 0);
    assert_eq!(a.body("excluded").await.as_deref(), Some("coast A edit"));
    settle(&a, &b).await;
    let payloads: Vec<Vec<u8>> = sqlx::query_scalar("SELECT payload FROM sync_version_payloads")
        .fetch_all(a.pool())
        .await
        .unwrap();
    assert!(payloads.iter().all(|payload| !payload
        .windows(space.len())
        .any(|window| window == space.as_bytes())));
    assert_eq!(a.body("excluded").await.as_deref(), Some("coast A edit"));
}

#[tokio::test]
async fn review_one_missing_file_withholds_every_memory_received_from_that_peer() {
    missing_plain_file_does_not_withhold_healthy_memories(false).await;
}

#[tokio::test]
async fn a_private_library_releases_received_memories_despite_unrelated_missing_plain_files() {
    missing_plain_file_does_not_withhold_healthy_memories(true).await;
}

async fn missing_plain_file_does_not_withhold_healthy_memories(private: bool) {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let c = Peer::new("device-c").await;
    if private {
        sqlx::query("INSERT INTO vault_format_requirements VALUES ('private_membership')")
            .execute(a.pool())
            .await
            .unwrap();
    }
    a.add_note("broken", "inland broken", "body").await;
    let hash = a.add_file("broken", b"bytes that go missing", false).await;
    let relpath: String =
        sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE content_hash = ?")
            .bind(&hash)
            .fetch_one(a.pool())
            .await
            .unwrap();
    std::fs::remove_file(a.attachments().join(relpath)).unwrap();
    a.add_note("fresh", "ordinary note", "body").await;
    for _ in 0..2 {
        let report = pull_between(&b, &a).await.unwrap();
        assert!(
            !report.is_complete(),
            "a missing file makes the pull incomplete"
        );
    }
    assert_eq!(
        b.count("SELECT COUNT(*) FROM memories WHERE id = 'fresh'")
            .await,
        1
    );
    assert_eq!(
        b.count("SELECT COUNT(*) FROM automatic_space_pending_receives")
            .await,
        0
    );
    let _ = pull_between(&c, &b).await;
    assert_eq!(
        c.count("SELECT COUNT(*) FROM memories WHERE id = 'fresh'")
            .await,
        1,
        "an unrelated memory from A is withheld from C; pending rows on B: {}",
        b.count("SELECT COUNT(*) FROM automatic_space_pending_receives")
            .await
    );
}

#[tokio::test]
async fn ordinary_libraries_do_not_fence_a_pull_cut_after_the_plain_commit() {
    let a = Peer::new("device-a").await;
    let mut b = Peer::new("device-b").await;
    let c = Peer::new("device-c").await;
    a.add_note("fresh", "ordinary note", "body").await;
    let cut = FailAt::arm(crate::sync::exchange::FaultPoint::AfterCommit);
    b.with_faults(cut.clone());
    assert!(pull_between(&b, &a).await.is_err());
    assert!(cut.fired());
    b.without_faults();
    assert_eq!(
        b.count("SELECT COUNT(*) FROM automatic_space_pending_receives")
            .await,
        0
    );
    pull_between(&c, &b).await.unwrap();
    assert_eq!(
        c.count("SELECT COUNT(*) FROM memories WHERE id = 'fresh'")
            .await,
        1
    );
}

#[tokio::test]
async fn an_inflight_plain_batch_does_not_recreate_an_unpaired_devices_receive_holds() {
    let remote = hex::encode([2u8; 32]);
    let a = Peer::new(&remote).await;
    let mut b = Peer::new("device-b").await;
    sqlx::query("INSERT INTO vault_format_requirements VALUES ('private_membership')")
        .execute(a.pool())
        .await
        .unwrap();
    a.add_note("before", "ordinary before unpair", "body").await;
    pull_between(&b, &a).await.unwrap();
    sqlx::query("INSERT INTO device_identity (id, device_index, device_name, device_platform, master_pub, device_pub, device_cert, x25519_pub) VALUES (1, 1, 'local', 'test', x'00', ?1, x'00', x'00')")
        .bind(&[1u8;32][..]).execute(b.pool()).await.unwrap();
    crate::sync::devices::note_authenticated_peer(b.pool(), 9, &[2; 32])
        .await
        .unwrap();
    sqlx::query("INSERT INTO automatic_space_pending_receives VALUES ('before', ?)")
        .bind(&remote)
        .execute(b.pool())
        .await
        .unwrap();
    crate::sync::devices::remove_remote_device(b.pool(), 9)
        .await
        .unwrap();
    a.add_note("after", "ordinary in flight", "body").await;
    let cut = FailAt::arm(crate::sync::exchange::FaultPoint::AfterCommit);
    b.with_faults(cut.clone());
    assert!(pull_between(&b, &a).await.is_err());
    assert!(cut.fired());
    b.without_faults();
    assert_eq!(
        b.count("SELECT COUNT(*) FROM memories WHERE id = 'after'")
            .await,
        1
    );
    assert_eq!(
        b.count("SELECT COUNT(*) FROM automatic_space_pending_receives")
            .await,
        0
    );
}
