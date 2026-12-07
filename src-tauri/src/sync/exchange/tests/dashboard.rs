use super::fixture::*;
use crate::aggregate::{read_space_descriptor, Package, SpaceDescriptorV1};
use crate::commands::spaces::dashboard::{hidden_memory_ids, set_visibility};
use crate::sync::exchange::{provider::local_hello, serve, PeerIdentity};
use crate::sync::protocol::{Frame, FrameIo};

#[tokio::test]
async fn dashboard_visibility_syncs_in_both_directions_without_changing_memory_content() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "Shared", "Kept body").await;
    a.exec(
        "INSERT INTO spaces (id, slug) VALUES ('quiet', 'quiet');
        INSERT INTO space_memories (space_id, memory_id) VALUES ('quiet', 'shared');",
    )
    .await;
    settle(&a, &b).await;
    let original = a.aggregate_bytes("shared").await;
    set_visibility(a.pool(), "quiet", true).await.unwrap();
    settle(&a, &b).await;
    assert_eq!(hidden_memory_ids(b.pool()).await.unwrap(), ["shared"]);
    assert_eq!(b.aggregate_bytes("shared").await, original);
    set_visibility(b.pool(), "quiet", false).await.unwrap();
    settle(&a, &b).await;
    assert!(hidden_memory_ids(a.pool()).await.unwrap().is_empty());
    for peer in [&a, &b] {
        assert_eq!(peer.open_conflicts().await, 0);
        assert_eq!(peer.dirty_count().await, 0);
    }
}

#[tokio::test]
async fn older_peers_are_refused_before_any_data_when_a_space_is_hidden() {
    use crate::sync::exchange::{provider::check_hello, pull};
    use crate::sync::protocol::ProtocolError;
    let new = Peer::new("device-a").await;
    let old = Peer::new("device-b").await;
    new.add_note("shared", "Shared", "body").await;
    new.exec("INSERT INTO spaces (id, slug) VALUES ('quiet', 'quiet'); INSERT INTO space_memories (space_id, memory_id) VALUES ('quiet', 'shared');").await;
    let mut hello = local_hello(&old.ctx).await;
    hello.space_dashboard_visibility = false;
    let old_json = serde_json::to_value(&hello).unwrap();
    assert!(old_json.get("space_dashboard_visibility").is_none());
    let hello = serde_json::from_value(old_json).unwrap();
    let identity = PeerIdentity {
        device: old.id.clone(),
    };
    check_hello(&new.ctx, &identity, &hello).await.unwrap();
    set_visibility(new.pool(), "quiet", true).await.unwrap();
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
            panic!("data sent before refusal")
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
    assert!(old.memory_ids().await.is_empty());
    assert_eq!(hidden_memory_ids(new.pool()).await.unwrap(), ["shared"]);
    set_visibility(new.pool(), "quiet", false).await.unwrap();
    check_hello(&new.ctx, &identity, &hello).await.unwrap();
    let mut conn = new.pool().acquire().await.unwrap();
    let descriptor = read_space_descriptor(&mut conn, "quiet")
        .await
        .unwrap()
        .unwrap();
    let bytes = descriptor.encode().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("hide_from_dashboard"));
    assert!(
        !SpaceDescriptorV1::decode(&bytes)
            .unwrap()
            .hide_from_dashboard
    );
}
