use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use iroh::endpoint::{presets, Connection};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayUrl, SecretKey};
use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
use tokio::sync::{mpsc, watch, Semaphore};
use tokio::task::JoinHandle;

use super::certificate::SyncCredentials;
use super::config::TransportConfig;
use super::connection_kind::{connection_kind, ConnectionKind};
use super::handshake::{
    authenticate, AuthenticatedConnection, HandshakeError, HandshakeLimits, Role, ALPN,
    CLOSE_COOLING_DOWN,
};
use super::peer_book::PeerBook;

const MDNS_SERVICE_NAME: &str = "nostuva-sync";
const BIND_TIMEOUT: Duration = Duration::from_secs(12);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
const REDIAL_INTERVAL: Duration = Duration::from_secs(15);
const MAX_CONCURRENT_HANDSHAKES: usize = 8;
const EVENT_BUFFER: usize = 64;
const COOLDOWN_ACCOUNT_MISMATCH: Duration = Duration::from_secs(300);
const COOLDOWN_REFUSED: Duration = Duration::from_secs(60);
const COOLDOWN_TRANSIENT: Duration = Duration::from_secs(10);
const CLOSE_REPLACED: u32 = 0x4002;
const CLOSE_SHUTDOWN: u32 = 0x4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryMode {
    Mdns,
    Disabled,
}

#[derive(Debug, Clone, Copy)]
pub struct TransportOptions {
    pub discovery: DiscoveryMode,
    pub direct_paths: bool,
}

#[cfg(test)]
impl TransportOptions {
    pub fn isolated() -> Self {
        Self {
            discovery: DiscoveryMode::Disabled,
            direct_paths: true,
        }
    }
}

impl Default for TransportOptions {
    fn default() -> Self {
        Self {
            discovery: DiscoveryMode::Mdns,
            direct_paths: true,
        }
    }
}

#[derive(Debug)]
pub enum TransportEvent {
    Discovered(EndpointId),
    Connected(AuthenticatedConnection),
    Disconnected(EndpointId),
    PathChanged {
        endpoint_id: EndpointId,
        kind: ConnectionKind,
    },
    Rejected {
        endpoint_id: EndpointId,
        account_mismatch: bool,
        reason: String,
    },
}

#[derive(Debug)]
pub enum TransportError {
    Config(String),
    Identity(String),
    Bind(String),
    Discovery(String),
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransportError::Config(message) => write!(f, "sync transport config: {message}"),
            TransportError::Identity(message) => write!(f, "sync transport identity: {message}"),
            TransportError::Bind(message) => write!(f, "sync transport could not start: {message}"),
            TransportError::Discovery(message) => {
                write!(f, "local network discovery could not start: {message}")
            }
        }
    }
}

impl std::error::Error for TransportError {}

struct Shared {
    endpoint: Endpoint,
    relay_urls: Vec<RelayUrl>,
    credentials: SyncCredentials,
    limits: HandshakeLimits,
    book: PeerBook<EndpointId, Connection>,
    events: mpsc::Sender<TransportEvent>,
    handshakes: Semaphore,
    next_session: AtomicU64,
}

pub struct IrohTransport {
    shared: Arc<Shared>,
    shutdown: watch::Sender<bool>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
}

fn cooldown_for(error: &HandshakeError) -> Duration {
    match error {
        _ if error.is_account_mismatch() => COOLDOWN_ACCOUNT_MISMATCH,
        HandshakeError::Refused => COOLDOWN_REFUSED,
        _ => COOLDOWN_TRANSIENT,
    }
}

fn should_dial(own: EndpointId, peer: EndpointId) -> bool {
    own.as_bytes() < peer.as_bytes()
}

impl Shared {
    async fn emit(&self, event: TransportEvent) {
        if self.events.send(event).await.is_err() {
            log::debug!("Sync transport event dropped: no receiver");
        }
    }

    async fn reject(&self, peer: EndpointId, error: HandshakeError) {
        self.book
            .cool_down(peer, Instant::now(), cooldown_for(&error));
        self.emit(TransportEvent::Rejected {
            endpoint_id: peer,
            account_mismatch: error.is_account_mismatch(),
            reason: error.to_string(),
        })
        .await;
    }

    fn address_of(&self, peer: EndpointId) -> EndpointAddr {
        self.relay_urls
            .iter()
            .cloned()
            .fold(EndpointAddr::new(peer), EndpointAddr::with_relay_url)
    }

    async fn admit(self: &Arc<Self>, authenticated: AuthenticatedConnection) {
        let peer = authenticated.peer().endpoint_id;
        let session = self.next_session.fetch_add(1, Ordering::Relaxed);
        let connection = authenticated.connection().clone();
        if let Some(replaced) = self.book.connected(peer, session, connection.clone()) {
            replaced.close(CLOSE_REPLACED.into(), b"replaced by a newer connection");
        }
        self.book.pin(peer);
        self.emit(TransportEvent::Connected(authenticated)).await;
        tokio::spawn(report_path_changes(
            Arc::clone(self),
            peer,
            connection.clone(),
        ));
        let shared = Arc::clone(self);
        tokio::spawn(async move {
            connection.closed().await;
            if shared.book.disconnected(&peer, session) {
                log::info!("Sync peer {} disconnected", peer.fmt_short());
                shared.emit(TransportEvent::Disconnected(peer)).await;
            }
        });
    }

    async fn dial_peer(self: &Arc<Self>, address: EndpointAddr) {
        let peer = address.id;
        if !self.book.begin_dial(peer, Instant::now()) {
            return;
        }
        let outcome = async {
            let connection =
                tokio::time::timeout(CONNECT_TIMEOUT, self.endpoint.connect(address, ALPN))
                    .await
                    .map_err(|_| HandshakeError::Timeout)?
                    .map_err(|e| HandshakeError::Io(e.to_string()))?;
            authenticate(connection, Role::Dialer, &self.credentials, self.limits).await
        }
        .await;
        match outcome {
            Ok(authenticated) => self.admit(authenticated).await,
            Err(error) => {
                log::warn!("Sync dial to {} failed: {error}", peer.fmt_short());
                self.book
                    .dial_failed(peer, Instant::now(), cooldown_for(&error));
                self.reject(peer, error).await;
            }
        }
    }

    async fn serve_incoming(self: &Arc<Self>, incoming: iroh::endpoint::Incoming) {
        let Ok(permit) = self.handshakes.try_acquire() else {
            log::warn!("Sync: too many handshakes in flight, refusing a connection");
            incoming.refuse();
            return;
        };
        let connection = match incoming.await {
            Ok(connection) => connection,
            Err(error) => {
                log::debug!("Sync: incoming connection failed: {error}");
                return;
            }
        };
        let peer = connection.remote_id();
        if self.book.is_cooling_down(&peer, Instant::now()) {
            log::debug!("Sync: refusing {} while cooling down", peer.fmt_short());
            connection.close(CLOSE_COOLING_DOWN.into(), b"try again later");
            return;
        }
        let outcome =
            authenticate(connection, Role::Listener, &self.credentials, self.limits).await;
        drop(permit);
        match outcome {
            Ok(authenticated) => self.admit(authenticated).await,
            Err(error) => self.reject(peer, error).await,
        }
    }
}

async fn report_path_changes(shared: Arc<Shared>, peer: EndpointId, connection: Connection) {
    let mut last_reported = None;
    let mut snapshots = connection.paths_stream();
    while snapshots.next().await.is_some() {
        let Some(kind) = connection_kind(&connection) else {
            continue;
        };
        if last_reported == Some(kind) {
            continue;
        }
        last_reported = Some(kind);
        log::info!("Sync peer {} is reached {kind:?}", peer.fmt_short());
        shared
            .emit(TransportEvent::PathChanged {
                endpoint_id: peer,
                kind,
            })
            .await;
    }
}

async fn accept_loop(shared: Arc<Shared>, mut shutdown: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            incoming = shared.endpoint.accept() => {
                let Some(incoming) = incoming else { break };
                let shared = Arc::clone(&shared);
                tokio::spawn(async move { shared.serve_incoming(incoming).await });
            }
        }
    }
}

fn dial_known_peers(shared: &Arc<Shared>) {
    let own = shared.endpoint.id();
    for peer in shared.book.known_peers() {
        if should_dial(own, peer) {
            dial_in_background(shared, peer);
        }
    }
}

fn dial_in_background(shared: &Arc<Shared>, peer: EndpointId) {
    let shared = Arc::clone(shared);
    tokio::spawn(async move { shared.dial_peer(shared.address_of(peer)).await });
}

async fn redial_loop(shared: Arc<Shared>, mut shutdown: watch::Receiver<bool>) {
    let mut redial = tokio::time::interval(REDIAL_INTERVAL);
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            _ = redial.tick() => dial_known_peers(&shared),
        }
    }
}

async fn discovery_loop(
    shared: Arc<Shared>,
    mut events: impl futures_util::Stream<Item = DiscoveryEvent> + Unpin,
    mut shutdown: watch::Receiver<bool>,
) {
    let own = shared.endpoint.id();
    let mut seen = std::collections::HashSet::new();
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            event = events.next() => match event {
                Some(DiscoveryEvent::Discovered { endpoint_info, .. }) => {
                    let peer = endpoint_info.endpoint_id;
                    if peer == own {
                        continue;
                    }
                    if seen.insert(peer) {
                        log::info!("Sync discovered {} on the local network", peer.fmt_short());
                        shared.emit(TransportEvent::Discovered(peer)).await;
                    }
                    if should_dial(own, peer) {
                        shared.book.remember(peer);
                        dial_in_background(&shared, peer);
                    }
                }
                Some(DiscoveryEvent::Expired { endpoint_id }) => {
                    seen.remove(&endpoint_id);
                    shared.book.forget(&endpoint_id);
                }
                Some(_) => {}
                None => break,
            }
        }
    }
}

async fn bind_endpoint(
    config: &TransportConfig,
    secret_key: SecretKey,
    direct_paths: bool,
) -> Result<Endpoint, TransportError> {
    let relay_mode = config
        .relay
        .relay_mode()
        .map_err(|e| TransportError::Config(e.to_string()))?;
    let mut builder = Endpoint::builder(presets::Minimal)
        .relay_mode(relay_mode)
        .secret_key(secret_key)
        .alpns(vec![ALPN.to_vec()]);
    if !direct_paths {
        builder = builder.clear_ip_transports();
    }
    #[cfg(test)]
    let builder = trust_test_relay_ca(builder);
    tokio::time::timeout(BIND_TIMEOUT, builder.bind())
        .await
        .map_err(|_| TransportError::Bind("binding the endpoint timed out".to_string()))?
        .map_err(|e| TransportError::Bind(e.to_string()))
}

#[cfg(test)]
const TEST_RELAY_CA_ENV: &str = "NOSTUVA_TEST_RELAY_CA_DER";

#[cfg(test)]
fn trust_test_relay_ca(builder: iroh::endpoint::Builder) -> iroh::endpoint::Builder {
    let Ok(path) = std::env::var(TEST_RELAY_CA_ENV) else {
        return builder;
    };
    let der = std::fs::read(&path).unwrap_or_else(|e| panic!("{TEST_RELAY_CA_ENV} {path}: {e}"));
    builder.ca_tls_config(iroh::tls::CaTlsConfig::custom_roots([
        rustls::pki_types::CertificateDer::from(der),
    ]))
}

impl IrohTransport {
    pub async fn start(
        config: &TransportConfig,
        secret_key: SecretKey,
        credentials: SyncCredentials,
        limits: HandshakeLimits,
    ) -> Result<(Self, mpsc::Receiver<TransportEvent>), TransportError> {
        Self::start_with(
            config,
            secret_key,
            credentials,
            limits,
            TransportOptions::default(),
        )
        .await
    }

    pub async fn start_with(
        config: &TransportConfig,
        secret_key: SecretKey,
        credentials: SyncCredentials,
        limits: HandshakeLimits,
        options: TransportOptions,
    ) -> Result<(Self, mpsc::Receiver<TransportEvent>), TransportError> {
        let bound_to = credentials
            .endpoint_id()
            .map_err(|e| TransportError::Identity(e.to_string()))?;
        if bound_to != secret_key.public() {
            return Err(TransportError::Identity(
                "the certificate is bound to a different transport key".to_string(),
            ));
        }
        let relay_urls = config
            .relay
            .relay_urls()
            .map_err(|e| TransportError::Config(e.to_string()))?;
        let endpoint = bind_endpoint(config, secret_key, options.direct_paths).await?;
        let (events_tx, events_rx) = mpsc::channel(EVENT_BUFFER);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let shared = Arc::new(Shared {
            endpoint,
            relay_urls,
            credentials,
            limits,
            book: PeerBook::new(),
            events: events_tx,
            handshakes: Semaphore::new(MAX_CONCURRENT_HANDSHAKES),
            next_session: AtomicU64::new(1),
        });
        let mut tasks = vec![
            tokio::spawn(accept_loop(Arc::clone(&shared), shutdown_rx.clone())),
            tokio::spawn(redial_loop(Arc::clone(&shared), shutdown_rx.clone())),
        ];
        if options.discovery == DiscoveryMode::Mdns {
            match start_mdns(&shared.endpoint).await {
                Ok(events) => tasks.push(tokio::spawn(discovery_loop(
                    Arc::clone(&shared),
                    events,
                    shutdown_rx,
                ))),
                Err(error) => {
                    tasks.iter().for_each(|task| task.abort());
                    shared.endpoint.close().await;
                    return Err(error);
                }
            }
        }
        log::info!(
            "Sync transport listening as {} (relay: {})",
            shared.endpoint.id().fmt_short(),
            match config.relay {
                super::config::RelayConfig::Disabled => "disabled",
                super::config::RelayConfig::Custom { .. } => "custom",
            }
        );
        Ok((
            Self {
                shared,
                shutdown: shutdown_tx,
                tasks: Mutex::new(tasks),
            },
            events_rx,
        ))
    }

    pub fn endpoint_id(&self) -> EndpointId {
        self.shared.endpoint.id()
    }

    pub fn pin_peers(&self, peers: impl IntoIterator<Item = EndpointId>) {
        let own = self.shared.endpoint.id();
        for peer in peers.into_iter().filter(|peer| *peer != own) {
            self.shared.book.pin(peer);
        }
        dial_known_peers(&self.shared);
    }

    pub fn unpin_peer(&self, peer: &EndpointId) {
        self.shared.book.unpin(peer);
    }

    pub fn bound_sockets(&self) -> Vec<std::net::SocketAddr> {
        self.shared.endpoint.bound_sockets()
    }

    #[cfg(test)]
    pub async fn wait_online(&self) {
        self.shared.endpoint.online().await
    }

    #[cfg(test)]
    pub fn announced_relay_urls(&self) -> Vec<RelayUrl> {
        self.shared.endpoint.addr().relay_urls().cloned().collect()
    }

    #[cfg(test)]
    pub fn address_lookup_service_count(&self) -> usize {
        self.shared.endpoint.address_lookup().unwrap().len()
    }

    #[cfg(test)]
    pub fn connected_peers(&self) -> Vec<EndpointId> {
        self.shared.book.connected_peers()
    }

    pub async fn dial(&self, address: EndpointAddr) {
        self.shared.dial_peer(address).await;
    }

    pub async fn shutdown(&self) {
        let _ = self.shutdown.send(true);
        let tasks = std::mem::take(&mut *self.tasks.lock().unwrap_or_else(|p| p.into_inner()));
        tasks.iter().for_each(|task| task.abort());
        for connection in self.shared.book.drain_connections() {
            connection.close(CLOSE_SHUTDOWN.into(), b"shutdown");
        }
        if tokio::time::timeout(SHUTDOWN_TIMEOUT, self.shared.endpoint.close())
            .await
            .is_err()
        {
            log::warn!("Sync transport endpoint did not close within {SHUTDOWN_TIMEOUT:?}");
        }
        log::info!("Sync transport stopped");
    }
}

async fn start_mdns(
    endpoint: &Endpoint,
) -> Result<impl futures_util::Stream<Item = DiscoveryEvent> + Unpin, TransportError> {
    let mdns = MdnsAddressLookup::builder()
        .service_name(MDNS_SERVICE_NAME)
        .build(endpoint.id())
        .map_err(|e| TransportError::Discovery(e.to_string()))?;
    let events = mdns.subscribe().await;
    endpoint
        .address_lookup()
        .map_err(|e| TransportError::Discovery(e.to_string()))?
        .add(mdns);
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::super::certificate::testing::{device, TestDevice};
    use super::*;
    use std::net::{Ipv4Addr, SocketAddr};

    fn test_limits() -> HandshakeLimits {
        HandshakeLimits {
            timeout: Duration::from_secs(3),
            max_frame_bytes: 4096,
        }
    }

    async fn start_isolated(device: TestDevice) -> (IrohTransport, mpsc::Receiver<TransportEvent>) {
        IrohTransport::start_with(
            &TransportConfig::default(),
            device.endpoint_key,
            device.credentials,
            test_limits(),
            TransportOptions::isolated(),
        )
        .await
        .unwrap()
    }

    fn loopback_address(transport: &IrohTransport) -> EndpointAddr {
        let port = transport
            .bound_sockets()
            .iter()
            .map(|socket| socket.port())
            .next()
            .unwrap();
        EndpointAddr::new(transport.endpoint_id())
            .with_ip_addr(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
    }

    async fn next_event(events: &mut mpsc::Receiver<TransportEvent>) -> TransportEvent {
        loop {
            let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
                .await
                .expect("no transport event within 10s")
                .expect("event channel closed");
            if !matches!(event, TransportEvent::PathChanged { .. }) {
                return event;
            }
        }
    }

    #[tokio::test]
    #[ignore = "pre-release: two real iroh endpoints authenticate over loopback UDP sockets"]
    async fn same_seed_devices_authenticate_over_real_iroh_connections() {
        let (alice, mut alice_events) = start_isolated(device(7, 0)).await;
        let (bob, mut bob_events) = start_isolated(device(7, 1)).await;

        alice.dial(loopback_address(&bob)).await;

        let TransportEvent::Connected(on_alice) = next_event(&mut alice_events).await else {
            panic!("alice should see bob connect");
        };
        let TransportEvent::Connected(on_bob) = next_event(&mut bob_events).await else {
            panic!("bob should see alice connect");
        };
        assert_eq!(on_alice.peer().endpoint_id, bob.endpoint_id());
        assert_eq!(on_alice.peer().device_index, 1);
        assert_eq!(on_bob.peer().endpoint_id, alice.endpoint_id());
        assert_eq!(on_bob.peer().device_index, 0);
        assert_eq!(alice.connected_peers(), vec![bob.endpoint_id()]);
        assert_eq!(bob.connected_peers(), vec![alice.endpoint_id()]);

        alice.shutdown().await;
        bob.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "pre-release: two real iroh endpoints reject a wrong seed over loopback UDP sockets"]
    async fn wrong_seed_is_rejected_locally_by_both_ends_and_nothing_connects() {
        let (alice, mut alice_events) = start_isolated(device(7, 0)).await;
        let (mallory, mut mallory_events) = start_isolated(device(8, 0)).await;

        alice.dial(loopback_address(&mallory)).await;

        match next_event(&mut alice_events).await {
            TransportEvent::Rejected {
                endpoint_id,
                account_mismatch,
                ..
            } => {
                assert_eq!(endpoint_id, mallory.endpoint_id());
                assert!(account_mismatch);
            }
            other => panic!("alice should reject mallory, got {other:?}"),
        }
        match next_event(&mut mallory_events).await {
            TransportEvent::Rejected {
                endpoint_id,
                account_mismatch,
                ..
            } => {
                assert_eq!(endpoint_id, alice.endpoint_id());
                assert!(account_mismatch);
            }
            other => panic!("mallory should reject alice, got {other:?}"),
        }
        assert!(alice.connected_peers().is_empty());
        assert!(mallory.connected_peers().is_empty());

        alice.shutdown().await;
        mallory.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "pre-release: real iroh endpoints prove a rejected peer is not redialed during the cooldown"]
    async fn rejected_peer_is_not_redialed_during_its_cooldown() {
        let (alice, mut alice_events) = start_isolated(device(7, 0)).await;
        let (mallory, _mallory_events) = start_isolated(device(8, 0)).await;
        let target = loopback_address(&mallory);

        alice.dial(target.clone()).await;
        assert!(matches!(
            next_event(&mut alice_events).await,
            TransportEvent::Rejected { .. }
        ));
        alice.dial(target).await;

        let second = tokio::time::timeout(Duration::from_millis(500), alice_events.recv()).await;
        assert!(
            second.is_err(),
            "a second dial must not run during the cooldown"
        );

        alice.shutdown().await;
        mallory.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "pre-release: two real iroh endpoints prove the cooling listener refuses and the dialer backs off"]
    async fn listener_in_cooldown_refuses_and_the_dialer_backs_off() {
        let (alice, mut alice_events) = start_isolated(device(7, 0)).await;
        let stranger = device(8, 0);
        let (stranger_key, stranger_credentials) =
            (stranger.endpoint_key.clone(), stranger.credentials.clone());
        let (first, mut first_events) = start_isolated(stranger).await;
        first.dial(loopback_address(&alice)).await;
        assert!(matches!(
            next_event(&mut alice_events).await,
            TransportEvent::Rejected { .. }
        ));
        assert!(matches!(
            next_event(&mut first_events).await,
            TransportEvent::Rejected { .. }
        ));
        first.shutdown().await;

        let (again, mut again_events) = start_isolated(TestDevice {
            endpoint_key: stranger_key,
            credentials: stranger_credentials,
        })
        .await;
        again.dial(loopback_address(&alice)).await;

        match next_event(&mut again_events).await {
            TransportEvent::Rejected {
                account_mismatch,
                reason,
                ..
            } => {
                assert!(!account_mismatch);
                assert!(reason.contains("not accepting connections"), "{reason}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert!(alice.connected_peers().is_empty());

        alice.shutdown().await;
        again.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "pre-release: a real iroh disconnect must reach the surviving endpoint"]
    async fn disconnect_is_reported_to_the_survivor() {
        let (alice, mut alice_events) = start_isolated(device(7, 0)).await;
        let (bob, mut bob_events) = start_isolated(device(7, 1)).await;
        alice.dial(loopback_address(&bob)).await;
        assert!(matches!(
            next_event(&mut alice_events).await,
            TransportEvent::Connected(_)
        ));
        assert!(matches!(
            next_event(&mut bob_events).await,
            TransportEvent::Connected(_)
        ));

        bob.shutdown().await;

        match next_event(&mut alice_events).await {
            TransportEvent::Disconnected(peer) => assert_eq!(peer, bob.endpoint_id()),
            other => panic!("expected a disconnect, got {other:?}"),
        }
        assert!(alice.connected_peers().is_empty());
        alice.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "pre-release: a real silent socket must be dropped by the handshake timeout"]
    async fn peer_that_never_speaks_is_dropped_within_the_timeout() {
        let silent = device(7, 1);
        let silent_key = silent.endpoint_key.clone();
        let raw = Endpoint::builder(presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .secret_key(silent_key)
            .alpns(vec![ALPN.to_vec()])
            .bind()
            .await
            .unwrap();
        let (alice, mut alice_events) = start_isolated(device(7, 0)).await;
        let port = raw.bound_sockets().iter().map(|s| s.port()).next().unwrap();
        let target =
            EndpointAddr::new(raw.id()).with_ip_addr(SocketAddr::from((Ipv4Addr::LOCALHOST, port)));

        let accepting = tokio::spawn({
            let raw = raw.clone();
            async move {
                let incoming = raw.accept().await.unwrap();
                let connection = incoming.await.unwrap();
                let _hold_open = connection.accept_bi().await;
                tokio::time::sleep(Duration::from_secs(6)).await;
            }
        });
        let started = Instant::now();
        alice.dial(target).await;

        match next_event(&mut alice_events).await {
            TransportEvent::Rejected {
                account_mismatch, ..
            } => assert!(!account_mismatch),
            other => panic!("expected a rejection, got {other:?}"),
        }
        assert!(started.elapsed() < Duration::from_secs(8));
        assert!(alice.connected_peers().is_empty());

        accepting.abort();
        alice.shutdown().await;
        raw.close().await;
    }

    #[tokio::test]
    async fn certificate_bound_to_another_transport_key_cannot_start_a_transport() {
        let one = device(7, 0);
        let two = device(7, 1);
        let result = IrohTransport::start_with(
            &TransportConfig::default(),
            one.endpoint_key,
            two.credentials,
            test_limits(),
            TransportOptions::isolated(),
        )
        .await;
        assert!(matches!(result, Err(TransportError::Identity(_))));
    }

    #[tokio::test]
    async fn invalid_custom_relay_fails_before_binding() {
        let one = device(7, 0);
        let config = TransportConfig {
            relay: super::super::config::RelayConfig::Custom { urls: Vec::new() },
        };
        let result = IrohTransport::start_with(
            &config,
            one.endpoint_key,
            one.credentials,
            test_limits(),
            TransportOptions::isolated(),
        )
        .await;
        assert!(matches!(result, Err(TransportError::Config(_))));
    }

    #[test]
    fn only_the_lower_endpoint_id_dials() {
        let a = device(7, 0).endpoint_key.public();
        let b = device(7, 1).endpoint_key.public();
        assert_ne!(should_dial(a, b), should_dial(b, a));
    }
}
