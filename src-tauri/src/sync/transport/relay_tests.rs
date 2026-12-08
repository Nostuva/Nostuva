use std::net::Ipv4Addr;
use std::time::Duration;

use iroh::RelayUrl;
use iroh_relay::server::{RelayConfig as RelayServerConfig, Server, ServerConfig};
use tokio::sync::mpsc;

use super::certificate::testing::{device, device_with_key, TestDevice};
use super::config::{RelayConfig, TransportConfig};
use super::connection_kind::ConnectionKind;
use super::handshake::HandshakeLimits;
use super::iroh_transport::{DiscoveryMode, IrohTransport, TransportEvent, TransportOptions};

struct LocalRelay {
    server: Server,
}

impl LocalRelay {
    async fn start() -> Self {
        let mut relay = RelayServerConfig::new((Ipv4Addr::LOCALHOST, 0));
        relay.key_cache_capacity = Some(64);
        let mut config = ServerConfig::default();
        config.relay = Some(relay);
        Self {
            server: Server::spawn(config).await.unwrap(),
        }
    }

    fn url(&self) -> RelayUrl {
        format!("http://{}", self.server.http_addr().unwrap())
            .parse()
            .unwrap()
    }

    fn config(&self) -> TransportConfig {
        TransportConfig {
            relay: RelayConfig::single(self.url().as_str()),
        }
    }
}

fn limits() -> HandshakeLimits {
    HandshakeLimits {
        timeout: Duration::from_secs(5),
        max_frame_bytes: 4096,
    }
}

async fn start(
    config: &TransportConfig,
    device: TestDevice,
    direct_paths: bool,
) -> (IrohTransport, mpsc::Receiver<TransportEvent>) {
    let (transport, events) = IrohTransport::start_with(
        config,
        device.endpoint_key,
        device.credentials,
        limits(),
        TransportOptions {
            discovery: DiscoveryMode::Disabled,
            direct_paths,
            port: None,
        },
    )
    .await
    .unwrap();
    transport.wait_online().await;
    (transport, events)
}

async fn next_event(events: &mut mpsc::Receiver<TransportEvent>) -> TransportEvent {
    tokio::time::timeout(Duration::from_secs(15), events.recv())
        .await
        .expect("no transport event within 15s")
        .expect("event channel closed")
}

async fn next_connection_event(events: &mut mpsc::Receiver<TransportEvent>) -> TransportEvent {
    loop {
        let event = next_event(events).await;
        if !matches!(event, TransportEvent::PathChanged { .. }) {
            return event;
        }
    }
}

async fn next_path(events: &mut mpsc::Receiver<TransportEvent>) -> ConnectionKind {
    loop {
        if let TransportEvent::PathChanged { kind, .. } = next_event(events).await {
            return kind;
        }
    }
}

async fn path_settles_on(
    events: &mut mpsc::Receiver<TransportEvent>,
    wanted: ConnectionKind,
) -> bool {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while tokio::time::Instant::now() < deadline {
        let Ok(Some(event)) = tokio::time::timeout(Duration::from_secs(1), events.recv()).await
        else {
            continue;
        };
        if matches!(event, TransportEvent::PathChanged { kind, .. } if kind == wanted) {
            return true;
        }
    }
    false
}

fn first_dialer_pins_second<'a>(first: &'a IrohTransport, second: &'a IrohTransport) {
    first.pin_peers([second.endpoint_id()]);
    second.pin_peers([first.endpoint_id()]);
}

#[tokio::test]
#[ignore = "pre-release: two iroh endpoints connect through an in-process relay with direct paths off"]
async fn same_seed_devices_connect_through_the_relay_when_direct_paths_are_blocked() {
    let relay = LocalRelay::start().await;
    let config = relay.config();
    let (alice, mut alice_events) = start(&config, device(7, 0), false).await;
    let (bob, mut bob_events) = start(&config, device(7, 1), false).await;

    first_dialer_pins_second(&alice, &bob);

    let TransportEvent::Connected(on_alice) = next_connection_event(&mut alice_events).await else {
        panic!("alice should see bob connect");
    };
    let TransportEvent::Connected(on_bob) = next_connection_event(&mut bob_events).await else {
        panic!("bob should see alice connect");
    };
    assert_eq!(on_alice.peer().endpoint_id, bob.endpoint_id());
    assert_eq!(on_bob.peer().endpoint_id, alice.endpoint_id());
    assert_eq!(next_path(&mut alice_events).await, ConnectionKind::Relayed);
    assert_eq!(next_path(&mut bob_events).await, ConnectionKind::Relayed);
    assert_eq!(alice.announced_relay_urls(), vec![relay.url()]);
    assert_eq!(bob.announced_relay_urls(), vec![relay.url()]);

    alice.shutdown().await;
    bob.shutdown().await;
}

#[tokio::test]
#[ignore = "pre-release: a wrong seed is rejected by both endpoints through an in-process relay"]
async fn wrong_seed_is_rejected_by_both_ends_through_the_relay() {
    let relay = LocalRelay::start().await;
    let config = relay.config();
    let (alice, mut alice_events) = start(&config, device(7, 0), false).await;
    let (mallory, mut mallory_events) = start(&config, device(8, 0), false).await;

    first_dialer_pins_second(&alice, &mallory);

    for (events, other) in [
        (&mut alice_events, mallory.endpoint_id()),
        (&mut mallory_events, alice.endpoint_id()),
    ] {
        match next_connection_event(events).await {
            TransportEvent::Rejected {
                endpoint_id,
                account_mismatch,
                ..
            } => {
                assert_eq!(endpoint_id, other);
                assert!(account_mismatch);
            }
            other => panic!("expected a rejection, got {other:?}"),
        }
    }
    assert!(alice.connected_peers().is_empty());
    assert!(mallory.connected_peers().is_empty());

    alice.shutdown().await;
    mallory.shutdown().await;
}

#[tokio::test]
#[ignore = "pre-release: a connection must move from the in-process relay to a direct path"]
async fn a_direct_path_replaces_the_relay_path_when_one_is_available() {
    let relay = LocalRelay::start().await;
    let config = relay.config();
    let (alice, mut alice_events) = start(&config, device(7, 0), true).await;
    let (bob, mut bob_events) = start(&config, device(7, 1), true).await;

    first_dialer_pins_second(&alice, &bob);

    assert!(matches!(
        next_connection_event(&mut alice_events).await,
        TransportEvent::Connected(_)
    ));
    assert!(matches!(
        next_connection_event(&mut bob_events).await,
        TransportEvent::Connected(_)
    ));
    assert!(path_settles_on(&mut alice_events, ConnectionKind::Direct).await);
    assert!(path_settles_on(&mut bob_events, ConnectionKind::Direct).await);

    alice.shutdown().await;
    bob.shutdown().await;
}

#[tokio::test]
#[ignore = "pre-release: a pinned peer that joins the in-process relay late must be dialed by the redial loop"]
async fn pinned_peer_that_joins_the_relay_later_is_dialed_by_the_redial() {
    let relay = LocalRelay::start().await;
    let config = relay.config();
    let (mut dialer, mut late) = (device(7, 0), device(7, 1));
    if dialer.endpoint_key.public().as_bytes() > late.endpoint_key.public().as_bytes() {
        std::mem::swap(&mut dialer, &mut late);
    }
    let late_id = late.endpoint_key.public();
    let (dialer, mut dialer_events) = start(&config, dialer, false).await;
    dialer.pin_peers([late_id]);

    tokio::time::sleep(Duration::from_secs(1)).await;
    let (late, mut late_events) = start(&config, late, false).await;
    late.pin_peers([dialer.endpoint_id()]);

    let waiting = Duration::from_secs(40);
    let on_dialer = tokio::time::timeout(waiting, next_connection_event(&mut dialer_events))
        .await
        .expect("the redial should reach the late peer");
    assert!(matches!(on_dialer, TransportEvent::Connected(_)));
    assert!(matches!(
        next_connection_event(&mut late_events).await,
        TransportEvent::Connected(_)
    ));

    dialer.shutdown().await;
    late.shutdown().await;
}

#[tokio::test]
#[ignore = "pre-release: binds a real endpoint on the default config and checks it has no relay"]
async fn default_config_binds_with_no_n0_address_lookup_and_no_relay() {
    let config = TransportConfig::default();
    let one = device(7, 0);
    let (transport, _events) = IrohTransport::start_with(
        &config,
        one.endpoint_key,
        one.credentials,
        limits(),
        TransportOptions {
            discovery: DiscoveryMode::Disabled,
            direct_paths: true,
            port: None,
        },
    )
    .await
    .unwrap();

    assert_eq!(transport.address_lookup_service_count(), 0);
    assert_eq!(config.relay, RelayConfig::Disabled);
    assert!(transport.announced_relay_urls().is_empty());

    transport.shutdown().await;
}

#[test]
fn production_transport_sources_never_reach_for_n0_defaults() {
    const FORBIDDEN: [&str; 9] = [
        "presets::N0",
        "RelayMode::Default",
        "RelayMode::Staging",
        "default_relay_mode",
        "PkarrPublisher",
        "PkarrResolver",
        "DnsAddressLookup",
        "N0_DNS_PKARR",
        "defaults::prod",
    ];
    let sources = [
        ("iroh_transport.rs", include_str!("iroh_transport.rs")),
        ("config.rs", include_str!("config.rs")),
        ("persisted.rs", include_str!("persisted.rs")),
        ("connection_kind.rs", include_str!("connection_kind.rs")),
        ("handshake.rs", include_str!("handshake.rs")),
        ("../engine.rs", include_str!("../engine.rs")),
    ];
    for (name, source) in sources {
        let production = source.split("#[cfg(test)]").next().unwrap();
        for token in FORBIDDEN {
            assert!(
                !production.contains(token),
                "{name} references {token}, an n0 default"
            );
        }
    }
}

mod probe {
    use super::*;
    use iroh::SecretKey;

    fn required(name: &str) -> String {
        std::env::var(name).unwrap_or_else(|_| panic!("{name} must be set"))
    }

    fn key_named(name: &str) -> SecretKey {
        SecretKey::from_bytes(&[name.bytes().next().unwrap(); 32])
    }

    #[derive(Debug, Default)]
    struct Observed {
        connected: bool,
        rejected_as_other_account: bool,
        paths: Vec<ConnectionKind>,
    }

    fn describe(event: &TransportEvent) -> String {
        match event {
            TransportEvent::Discovered(peer) => format!("discovered {}", peer.fmt_short()),
            TransportEvent::Connected(connection) => format!(
                "connected to device {} ({})",
                connection.peer().device_index,
                connection.peer().endpoint_id.fmt_short()
            ),
            TransportEvent::Disconnected(peer) => format!("disconnected from {}", peer.fmt_short()),
            TransportEvent::PathChanged { kind, .. } => format!("path is now {kind:?}"),
            TransportEvent::Addresses { addresses, .. } => format!("reached at {addresses:?}"),
            TransportEvent::Rejected {
                endpoint_id,
                account_mismatch,
                reason,
            } => format!(
                "rejected {} (other account: {account_mismatch}): {reason}",
                endpoint_id.fmt_short()
            ),
        }
    }

    fn observe(observed: &mut Observed, event: &TransportEvent) {
        match event {
            TransportEvent::Connected(_) => observed.connected = true,
            TransportEvent::PathChanged { kind, .. } => observed.paths.push(*kind),
            TransportEvent::Rejected {
                account_mismatch: true,
                ..
            } => observed.rejected_as_other_account = true,
            _ => {}
        }
    }

    fn assert_expectation(expectation: &str, observed: &Observed) {
        match expectation {
            "relayed" => {
                assert!(observed.connected, "never connected: {observed:?}");
                assert!(
                    !observed.paths.is_empty()
                        && observed
                            .paths
                            .iter()
                            .all(|kind| *kind == ConnectionKind::Relayed),
                    "expected only relayed paths: {observed:?}"
                );
            }
            "direct" => {
                assert!(observed.connected, "never connected: {observed:?}");
                assert_eq!(
                    observed.paths.last(),
                    Some(&ConnectionKind::Direct),
                    "expected the final path to be direct: {observed:?}"
                );
            }
            "rejected" => {
                assert!(
                    observed.rejected_as_other_account && !observed.connected,
                    "expected a wrong-account rejection and no connection: {observed:?}"
                );
            }
            other => panic!("unknown PROBE_EXPECT {other}"),
        }
    }

    #[tokio::test]
    #[ignore = "driven by relay/check-relay.sh against a live relay"]
    async fn relay_probe() {
        let name = required("PROBE_NAME");
        let peer = required("PROBE_PEER");
        let seed: u8 = required("PROBE_SEED").parse().unwrap();
        let device_index: u32 = required("PROBE_DEVICE").parse().unwrap();
        let seconds: u64 = required("PROBE_SECONDS").parse().unwrap();
        let expectation = required("PROBE_EXPECT");
        let config = TransportConfig {
            relay: RelayConfig::single(&required("PROBE_RELAY_URL")),
        };
        let own = device_with_key(seed, device_index, key_named(&name));
        let (transport, mut events) = IrohTransport::start_with(
            &config,
            own.endpoint_key,
            own.credentials,
            limits(),
            TransportOptions {
                discovery: DiscoveryMode::Disabled,
                direct_paths: std::env::var("PROBE_RELAY_ONLY").is_err(),
                port: None,
            },
        )
        .await
        .unwrap();
        println!(
            "PROBE {name} seed {seed} device {device_index} id {} relay {}",
            transport.endpoint_id().fmt_short(),
            required("PROBE_RELAY_URL")
        );
        transport.pin_peers([key_named(&peer).public()]);

        let mut observed = Observed::default();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
        let started = std::time::Instant::now();
        while let Ok(Some(event)) = tokio::time::timeout_at(deadline, events.recv()).await {
            println!(
                "PROBE {name} +{:.1}s {}",
                started.elapsed().as_secs_f32(),
                describe(&event)
            );
            observe(&mut observed, &event);
        }
        println!("PROBE {name} observed {observed:?}");
        transport.shutdown().await;
        assert_expectation(&expectation, &observed);
    }
}
