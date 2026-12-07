use std::time::Duration;

use tokio::io::{duplex, split, AsyncWriteExt};

use super::fixture::*;
use crate::sync::exchange::{pull, serve, PeerIdentity};
use crate::sync::protocol::{
    BlobKey, Formats, Frame, FrameIo, HelloFrame, ManifestScope, ProtocolError, CHUNK_BYTES,
    MAX_FRAME_BYTES, MAX_NEED_ITEMS, PROTOCOL_VERSION,
};

fn hello_for(peer: &Peer, formats: Formats) -> Frame {
    Frame::Hello(HelloFrame {
        protocol: PROTOCOL_VERSION,
        device_id: peer.id.as_str().to_string(),
        formats,
        chunk_bytes: CHUNK_BYTES as u32,
        profile: None,
        space_dashboard_visibility: false,
        automatic_spaces: false,
        protected_automatic_spaces: false,
        requires_private_membership: false,
    })
}

struct Wire {
    client: FrameIo<
        tokio::io::ReadHalf<tokio::io::DuplexStream>,
        tokio::io::WriteHalf<tokio::io::DuplexStream>,
    >,
    server_result: tokio::task::JoinHandle<Result<(), ProtocolError>>,
}

fn serve_against(provider: &Peer, client_identity: &Peer) -> Wire {
    let (client_end, server_end) = duplex(256 * 1024);
    let (cr, cw) = split(client_end);
    let (sr, sw) = split(server_end);
    let ctx = provider.ctx.clone();
    let identity = PeerIdentity {
        device: client_identity.id.clone(),
    };
    let server_result = tokio::spawn(async move {
        let mut io = FrameIo::new(sr, sw, Duration::from_secs(2));
        serve(&ctx, &identity, &mut io).await
    });
    Wire {
        client: FrameIo::new(cr, cw, Duration::from_secs(2)),
        server_result,
    }
}

#[tokio::test]
async fn a_hello_with_other_data_formats_is_refused_before_any_data() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    provider.seed_library("alpha", 2).await;
    let mut wire = serve_against(&provider, &client);
    let mut formats = Formats::current();
    formats.aggregate += 1;

    wire.client
        .send(&hello_for(&client, formats))
        .await
        .unwrap();

    let answer = wire.client.receive_frame().await.unwrap();
    assert!(matches!(answer, Frame::Fault { .. }), "{answer:?}");
    assert!(matches!(
        wire.server_result.await.unwrap(),
        Err(ProtocolError::Unsupported(_))
    ));
}

#[tokio::test]
async fn a_build_with_another_package_format_is_refused_at_hello() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let mut wire = serve_against(&provider, &client);
    let mut formats = Formats::current();
    formats.aggregate += 1;

    wire.client
        .send(&hello_for(&client, formats))
        .await
        .unwrap();

    let answer = wire.client.receive_frame().await.unwrap();
    assert!(matches!(answer, Frame::Fault { .. }), "{answer:?}");
    assert!(matches!(
        wire.server_result.await.unwrap(),
        Err(ProtocolError::Unsupported(_))
    ));
}

#[tokio::test]
async fn another_exchange_protocol_is_refused_at_hello() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let mut wire = serve_against(&provider, &client);
    let hello = Frame::Hello(HelloFrame {
        protocol: PROTOCOL_VERSION + 1,
        device_id: client.id.as_str().to_string(),
        formats: Formats::current(),
        chunk_bytes: CHUNK_BYTES as u32,
        profile: None,
        space_dashboard_visibility: false,
        automatic_spaces: false,
        protected_automatic_spaces: false,
        requires_private_membership: false,
    });

    wire.client.send(&hello).await.unwrap();

    let answer = wire.client.receive_frame().await.unwrap();
    assert!(matches!(answer, Frame::Fault { .. }), "{answer:?}");
    match wire.server_result.await.unwrap() {
        Err(ProtocolError::Unsupported(message)) => {
            assert!(
                message.contains(&format!("sync protocol {}", PROTOCOL_VERSION + 1)),
                "{message}"
            )
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn two_devices_with_the_same_identity_refuse_to_sync() {
    let provider = Peer::new("device-a").await;
    let twin = Peer::new("device-a").await;
    let mut wire = serve_against(&provider, &twin);

    wire.client
        .send(&hello_for(&twin, Formats::current()))
        .await
        .unwrap();

    assert!(matches!(
        wire.client.receive_frame().await.unwrap(),
        Frame::Fault { .. }
    ));
    assert!(matches!(
        wire.server_result.await.unwrap(),
        Err(ProtocolError::SameDevice)
    ));
}

#[tokio::test]
async fn data_requests_before_hello_are_refused() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let mut wire = serve_against(&provider, &client);

    wire.client
        .send(&Frame::ManifestRequest {
            scope: ManifestScope::Plain,
            after: None,
            limit: 10,
        })
        .await
        .unwrap();

    assert!(matches!(
        wire.client.receive_frame().await.unwrap(),
        Frame::Fault { .. }
    ));
    assert!(wire.server_result.await.unwrap().is_err());
}

#[tokio::test]
async fn asking_for_more_items_than_the_limit_is_refused() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let mut wire = serve_against(&provider, &client);
    wire.client
        .send(&hello_for(&client, Formats::current()))
        .await
        .unwrap();
    wire.client.receive_frame().await.unwrap();

    let too_many = (0..=MAX_NEED_ITEMS).map(|i| format!("{i:032x}")).collect();
    wire.client
        .send(&Frame::NeedVersions {
            version_ids: too_many,
        })
        .await
        .unwrap();

    assert!(matches!(
        wire.client.receive_frame().await.unwrap(),
        Frame::Fault { .. }
    ));
    assert!(matches!(
        wire.server_result.await.unwrap(),
        Err(ProtocolError::Limit(_))
    ));
}

#[tokio::test]
async fn malformed_keys_are_refused() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let mut wire = serve_against(&provider, &client);
    wire.client
        .send(&hello_for(&client, Formats::current()))
        .await
        .unwrap();
    wire.client.receive_frame().await.unwrap();

    wire.client
        .send(&Frame::NeedBlobs {
            items: vec![BlobKey::File("../../etc/passwd".to_string())],
        })
        .await
        .unwrap();

    assert!(matches!(
        wire.client.receive_frame().await.unwrap(),
        Frame::Fault { .. }
    ));
    assert!(wire.server_result.await.unwrap().is_err());
}

#[tokio::test]
async fn an_oversized_length_prefix_is_rejected_without_allocating_it() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let (client_end, server_end) = duplex(1024);
    let (_cr, mut cw) = split(client_end);
    let (sr, sw) = split(server_end);
    let ctx = provider.ctx.clone();
    let identity = PeerIdentity {
        device: client.id.clone(),
    };
    let server = tokio::spawn(async move {
        let mut io = FrameIo::new(sr, sw, Duration::from_secs(2));
        serve(&ctx, &identity, &mut io).await
    });

    cw.write_all(&((MAX_FRAME_BYTES as u32 + 1).to_be_bytes()))
        .await
        .unwrap();

    assert!(matches!(
        server.await.unwrap(),
        Err(ProtocolError::FrameTooLarge(_))
    ));
}

#[tokio::test]
async fn garbage_instead_of_a_frame_is_rejected() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let (client_end, server_end) = duplex(1024);
    let (_cr, mut cw) = split(client_end);
    let (sr, sw) = split(server_end);
    let ctx = provider.ctx.clone();
    let identity = PeerIdentity {
        device: client.id.clone(),
    };
    let server = tokio::spawn(async move {
        let mut io = FrameIo::new(sr, sw, Duration::from_secs(2));
        serve(&ctx, &identity, &mut io).await
    });

    let junk = b"not json at all";
    let mut frame = ((4 + junk.len()) as u32).to_be_bytes().to_vec();
    frame.extend_from_slice(&(junk.len() as u32).to_be_bytes());
    frame.extend_from_slice(junk);
    cw.write_all(&frame).await.unwrap();

    assert!(matches!(
        server.await.unwrap(),
        Err(ProtocolError::Malformed(_))
    ));
}

#[tokio::test]
async fn a_silent_peer_times_out_instead_of_hanging_the_session() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let (client_end, server_end) = duplex(1024);
    let (_cr, _cw) = split(client_end);
    let (sr, sw) = split(server_end);
    let ctx = provider.ctx.clone();
    let identity = PeerIdentity {
        device: client.id.clone(),
    };

    let mut io = FrameIo::new(sr, sw, Duration::from_millis(300));
    let outcome = serve(&ctx, &identity, &mut io).await;

    assert!(matches!(outcome, Err(ProtocolError::Timeout)));
}

async fn run_scripted_provider<F, Fut>(
    puller: &Peer,
    script: F,
) -> Result<crate::sync::exchange::PullReport, ProtocolError>
where
    F: FnOnce(
            FrameIo<
                tokio::io::ReadHalf<tokio::io::DuplexStream>,
                tokio::io::WriteHalf<tokio::io::DuplexStream>,
            >,
        ) -> Fut
        + Send
        + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let (puller_end, provider_end) = duplex(256 * 1024);
    let (pr, pw) = split(puller_end);
    let (sr, sw) = split(provider_end);
    let scripted = tokio::spawn(script(FrameIo::new(sr, sw, Duration::from_secs(2))));
    let mut io = FrameIo::new(pr, pw, Duration::from_secs(2));
    let impostor = PeerIdentity {
        device: device("device-z"),
    };
    let outcome = pull(&puller.ctx, &impostor, &mut io).await;
    scripted.abort();
    outcome
}

fn scripted_hello() -> Frame {
    Frame::Hello(HelloFrame {
        protocol: PROTOCOL_VERSION,
        device_id: "device-z".to_string(),
        formats: Formats::current(),
        chunk_bytes: CHUNK_BYTES as u32,
        profile: None,
        space_dashboard_visibility: false,
        automatic_spaces: false,
        protected_automatic_spaces: false,
        requires_private_membership: false,
    })
}

#[tokio::test]
async fn a_manifest_cursor_that_does_not_advance_ends_the_session() {
    let puller = Peer::new("device-b").await;
    let outcome = run_scripted_provider(&puller, |mut io| async move {
        io.receive_frame().await.unwrap();
        io.send(&scripted_hello()).await.unwrap();
        loop {
            if io.receive_frame().await.is_err() {
                return;
            }
            io.send(&Frame::ManifestPage {
                scope: ManifestScope::Vault,
                entries: vec![],
                next: Some("2:same".to_string()),
                requires_private_membership: false,
            })
            .await
            .unwrap();
        }
    })
    .await;

    assert!(
        matches!(outcome, Err(ProtocolError::Malformed(_))),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn a_peer_answering_with_the_wrong_scope_is_rejected() {
    let puller = Peer::new("device-b").await;
    let outcome = run_scripted_provider(&puller, |mut io| async move {
        io.receive_frame().await.unwrap();
        io.send(&scripted_hello()).await.unwrap();
        io.receive_frame().await.unwrap();
        io.send(&Frame::ManifestPage {
            scope: ManifestScope::Plain,
            entries: vec![],
            next: None,
            requires_private_membership: false,
        })
        .await
        .unwrap();
        let _ = io.receive_frame().await;
    })
    .await;

    assert!(
        matches!(outcome, Err(ProtocolError::Unexpected(_))),
        "{outcome:?}"
    );
}

async fn greeted_wire(provider: &Peer, client: &Peer) -> Wire {
    let mut wire = serve_against(provider, client);
    wire.client
        .send(&hello_for(client, Formats::current()))
        .await
        .unwrap();
    wire.client.receive_frame().await.unwrap();
    wire
}

#[tokio::test]
async fn a_resume_request_for_anything_but_a_file_or_object_is_refused() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let mut wire = greeted_wire(&provider, &client).await;

    wire.client
        .send(&Frame::NeedBlobFrom {
            key: BlobKey::Sealed("a".repeat(32)),
            from_chunk: 1,
            prefix_sha256: "0".repeat(64),
        })
        .await
        .unwrap();

    assert!(matches!(
        wire.client.receive_frame().await.unwrap(),
        Frame::Fault { .. }
    ));
    assert!(matches!(
        wire.server_result.await.unwrap(),
        Err(ProtocolError::Malformed(_))
    ));
}

#[tokio::test]
async fn a_resume_request_with_a_malformed_prefix_hash_is_refused() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    let mut wire = greeted_wire(&provider, &client).await;

    wire.client
        .send(&Frame::NeedBlobFrom {
            key: BlobKey::File("a".repeat(64)),
            from_chunk: 1,
            prefix_sha256: "../../etc/passwd".to_string(),
        })
        .await
        .unwrap();

    assert!(matches!(
        wire.client.receive_frame().await.unwrap(),
        Frame::Fault { .. }
    ));
}

#[tokio::test]
async fn a_resume_point_beyond_the_file_restarts_from_the_first_chunk() {
    let provider = Peer::new("device-a").await;
    let client = Peer::new("device-b").await;
    provider.add_note("n", "N", "b").await;
    let hash = provider.add_file("n", &vec![5u8; 300_000], false).await;
    let mut wire = greeted_wire(&provider, &client).await;

    wire.client
        .send(&Frame::NeedBlobFrom {
            key: BlobKey::File(hash),
            from_chunk: 500,
            prefix_sha256: "0".repeat(64),
        })
        .await
        .unwrap();

    match wire.client.receive_frame().await.unwrap() {
        Frame::BlobStart {
            from_chunk, len, ..
        } => {
            assert_eq!(from_chunk, 0);
            assert_eq!(len, 300_000);
        }
        other => panic!("expected a blob start, got {}", other.name()),
    }
}

#[tokio::test]
async fn a_provider_that_resumes_from_a_chunk_nobody_asked_for_is_refused() {
    use super::super::partial::ResumePoint;
    use super::super::transfer::{receive_blob, Sink};
    use crate::sync::exchange::NoFaults;

    let (near, far) = duplex(64 * 1024);
    let (nr, nw) = split(near);
    let (fr, fw) = split(far);
    let key = BlobKey::File("a".repeat(64));
    let liar = {
        let key = key.clone();
        tokio::spawn(async move {
            let mut io = FrameIo::new(fr, fw, Duration::from_secs(2));
            io.send(&Frame::BlobStart {
                key,
                len: 10 * CHUNK_BYTES as u64,
                sha256: "0".repeat(64),
                from_chunk: 7,
            })
            .await
            .unwrap();
        })
    };
    let mut io = FrameIo::new(nr, nw, Duration::from_secs(2));
    let mut bytes = Vec::new();
    let mut chunks = 0;

    let outcome = receive_blob(
        &mut io,
        &key,
        10 * CHUNK_BYTES as u64,
        Sink::Memory(&mut bytes),
        ResumePoint::fresh(),
        &NoFaults,
        &mut chunks,
    )
    .await;

    liar.await.unwrap();
    assert!(matches!(outcome, Err(ProtocolError::Malformed(_))));
}

#[tokio::test]
async fn a_chunk_before_the_last_that_is_not_full_size_is_refused() {
    use super::super::partial::ResumePoint;
    use super::super::transfer::{receive_blob, Sink};
    use crate::sync::exchange::NoFaults;

    let (near, far) = duplex(1024 * 1024);
    let (nr, nw) = split(near);
    let (fr, fw) = split(far);
    let key = BlobKey::File("b".repeat(64));
    let sender = {
        let key = key.clone();
        tokio::spawn(async move {
            let mut io = FrameIo::new(fr, fw, Duration::from_secs(2));
            io.send(&Frame::BlobStart {
                key: key.clone(),
                len: 1000,
                sha256: "0".repeat(64),
                from_chunk: 0,
            })
            .await
            .unwrap();
            io.send_with_data(
                &Frame::BlobChunk {
                    key,
                    index: 0,
                    last: false,
                },
                &[1u8; 400],
            )
            .await
            .unwrap();
        })
    };
    let mut io = FrameIo::new(nr, nw, Duration::from_secs(2));
    let mut bytes = Vec::new();
    let mut chunks = 0;

    let outcome = receive_blob(
        &mut io,
        &key,
        1000,
        Sink::Memory(&mut bytes),
        ResumePoint::fresh(),
        &NoFaults,
        &mut chunks,
    )
    .await;

    sender.await.unwrap();
    assert!(matches!(outcome, Err(ProtocolError::Malformed(_))));
}
