use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iroh::EndpointId;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::iroh_transport::{IrohTransport, TransportEvent};
use super::radio::{DiscoveryRadio, RadioHold};

const RETRY_DELAY: Duration = Duration::from_secs(10);
const EVENT_BUFFER: usize = 64;

pub type StartedTransport = (IrohTransport, mpsc::Receiver<TransportEvent>);
pub type TransportFactory = Arc<
    dyn Fn() -> Pin<Box<dyn Future<Output = Result<StartedTransport, String>> + Send>>
        + Send
        + Sync,
>;

#[derive(Debug)]
pub enum HostEvent {
    Up(EndpointId),
    Down,
    Failed(String),
    Transport(TransportEvent),
}

struct Active {
    transport: Arc<IrohTransport>,
    forwarder: JoinHandle<()>,
    hold: RadioHold,
}

struct Collaborators {
    factory: TransportFactory,
    radio: Arc<dyn DiscoveryRadio>,
    events: mpsc::Sender<HostEvent>,
    retry_delay: Duration,
    current: CurrentTransport,
}

type CurrentTransport = Arc<Mutex<Option<Arc<IrohTransport>>>>;

pub struct TransportHost {
    running: watch::Sender<bool>,
    task: Mutex<Option<JoinHandle<()>>>,
    current: CurrentTransport,
}

impl TransportHost {
    pub async fn start(
        factory: TransportFactory,
        radio: Arc<dyn DiscoveryRadio>,
        foreground: watch::Receiver<bool>,
    ) -> Result<(Self, mpsc::Receiver<HostEvent>), String> {
        Self::start_with_retry(factory, radio, foreground, RETRY_DELAY).await
    }

    pub async fn start_with_retry(
        factory: TransportFactory,
        radio: Arc<dyn DiscoveryRadio>,
        foreground: watch::Receiver<bool>,
        retry_delay: Duration,
    ) -> Result<(Self, mpsc::Receiver<HostEvent>), String> {
        let (events_tx, events_rx) = mpsc::channel(EVENT_BUFFER);
        let current = CurrentTransport::default();
        let collaborators = Collaborators {
            factory,
            radio,
            events: events_tx,
            retry_delay,
            current: Arc::clone(&current),
        };
        let initial = if *foreground.borrow() {
            Some(bring_up(&collaborators).await?)
        } else {
            None
        };
        let (running_tx, running_rx) = watch::channel(true);
        let task = tokio::spawn(reconcile(collaborators, running_rx, foreground, initial));
        Ok((
            Self {
                running: running_tx,
                task: Mutex::new(Some(task)),
                current,
            },
            events_rx,
        ))
    }

    pub fn address(&self) -> Option<iroh::EndpointAddr> {
        let current = self.current.lock().unwrap_or_else(|p| p.into_inner());
        current.as_ref().map(|transport| transport.address())
    }

    pub fn pin_peer_at(&self, peer: EndpointId, addresses: Vec<std::net::SocketAddr>) {
        let current = self.current.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(transport) = current.as_ref() {
            transport.pin_peers_at([(peer, addresses)]);
        }
    }

    pub fn unpin_peer(&self, peer: &EndpointId) {
        let current = self.current.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(transport) = current.as_ref() {
            transport.unpin_peer(peer);
        }
    }

    pub async fn stop(&self) {
        self.running.send_replace(false);
        let task = self.task.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(task) = task {
            let _ = task.await;
        }
    }
}

async fn bring_up(collaborators: &Collaborators) -> Result<Active, String> {
    let hold = collaborators.radio.hold()?;
    let (transport, mut transport_events) = (collaborators.factory)().await?;
    let transport = Arc::new(transport);
    let endpoint_id = transport.endpoint_id();
    let events = collaborators.events.clone();
    let forwarder = tokio::spawn(async move {
        while let Some(event) = transport_events.recv().await {
            if events.send(HostEvent::Transport(event)).await.is_err() {
                break;
            }
        }
    });
    *collaborators
        .current
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = Some(Arc::clone(&transport));
    let _ = collaborators.events.send(HostEvent::Up(endpoint_id)).await;
    Ok(Active {
        transport,
        forwarder,
        hold,
    })
}

async fn tear_down(active: Active, collaborators: &Collaborators) {
    collaborators
        .current
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    active.transport.shutdown().await;
    active.forwarder.abort();
    drop(active.hold);
    let _ = collaborators.events.send(HostEvent::Down).await;
}

async fn reconcile(
    collaborators: Collaborators,
    mut running: watch::Receiver<bool>,
    mut foreground: watch::Receiver<bool>,
    mut active: Option<Active>,
) {
    loop {
        let keep_running = *running.borrow_and_update();
        let in_foreground = *foreground.borrow_and_update();
        let mut retry_pending = false;
        match (keep_running && in_foreground, active.is_some()) {
            (true, false) => match bring_up(&collaborators).await {
                Ok(started) => active = Some(started),
                Err(error) => {
                    log::warn!("Sync transport could not come up: {error}");
                    let _ = collaborators.events.send(HostEvent::Failed(error)).await;
                    retry_pending = true;
                }
            },
            (false, true) => {
                if let Some(stale) = active.take() {
                    tear_down(stale, &collaborators).await;
                }
            }
            _ => {}
        }
        if !keep_running {
            break;
        }
        tokio::select! {
            changed = running.changed() => if changed.is_err() { break },
            changed = foreground.changed() => if changed.is_err() { break },
            _ = tokio::time::sleep(collaborators.retry_delay), if retry_pending => {}
        }
    }
    if let Some(stale) = active.take() {
        tear_down(stale, &collaborators).await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::super::certificate::testing::{device, TestDevice};
    use super::super::config::TransportConfig;
    use super::super::handshake::HandshakeLimits;
    use super::super::iroh_transport::TransportOptions;
    use super::*;

    #[derive(Default)]
    struct CountingRadio {
        held: AtomicUsize,
        acquired: AtomicUsize,
        refuse: AtomicBool,
    }

    impl DiscoveryRadio for Arc<CountingRadio> {
        fn hold(&self) -> Result<RadioHold, String> {
            if self.refuse.load(Ordering::SeqCst) {
                return Err("no radio".to_string());
            }
            self.held.fetch_add(1, Ordering::SeqCst);
            self.acquired.fetch_add(1, Ordering::SeqCst);
            let radio = Arc::clone(self);
            Ok(RadioHold::releasing(move || {
                radio.held.fetch_sub(1, Ordering::SeqCst);
            }))
        }
    }

    fn radio() -> (Arc<CountingRadio>, Arc<dyn DiscoveryRadio>) {
        let counting = Arc::new(CountingRadio::default());
        let shared: Arc<dyn DiscoveryRadio> = Arc::new(Arc::clone(&counting));
        (counting, shared)
    }

    fn isolated_factory(device: TestDevice, failures: Arc<AtomicUsize>) -> TransportFactory {
        Arc::new(move || {
            let key = device.endpoint_key.clone();
            let credentials = device.credentials.clone();
            let failures = Arc::clone(&failures);
            Box::pin(async move {
                if failures
                    .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                        left.checked_sub(1)
                    })
                    .is_ok()
                {
                    return Err("bind refused".to_string());
                }
                IrohTransport::start_with(
                    &TransportConfig::default(),
                    key,
                    credentials,
                    HandshakeLimits::default(),
                    TransportOptions::isolated(),
                )
                .await
                .map_err(|e| e.to_string())
            })
        })
    }

    fn healthy_factory() -> TransportFactory {
        isolated_factory(device(7, 0), Arc::new(AtomicUsize::new(0)))
    }

    async fn next_host_event(events: &mut mpsc::Receiver<HostEvent>) -> HostEvent {
        tokio::time::timeout(Duration::from_secs(10), events.recv())
            .await
            .expect("no host event within 10s")
            .expect("host event channel closed")
    }

    fn foreground_flag(initial: bool) -> (watch::Sender<bool>, watch::Receiver<bool>) {
        watch::channel(initial)
    }

    #[tokio::test]
    async fn starting_in_the_foreground_holds_the_radio_and_binds() {
        let (counting, shared) = radio();
        let (_flag, foreground) = foreground_flag(true);
        let (host, mut events) = TransportHost::start(healthy_factory(), shared, foreground)
            .await
            .unwrap();

        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Up(_)
        ));
        assert_eq!(counting.held.load(Ordering::SeqCst), 1);

        host.stop().await;
        assert_eq!(counting.held.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn going_to_the_background_releases_the_radio_and_returning_rebinds_the_same_identity() {
        let (counting, shared) = radio();
        let (flag, foreground) = foreground_flag(true);
        let (host, mut events) = TransportHost::start(healthy_factory(), shared, foreground)
            .await
            .unwrap();
        let HostEvent::Up(first) = next_host_event(&mut events).await else {
            panic!("expected the transport to come up");
        };

        flag.send_replace(false);
        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Down
        ));
        assert_eq!(counting.held.load(Ordering::SeqCst), 0);

        flag.send_replace(true);
        let HostEvent::Up(second) = next_host_event(&mut events).await else {
            panic!("expected the transport to rebind");
        };
        assert_eq!(first, second);
        assert_eq!(counting.held.load(Ordering::SeqCst), 1);
        assert_eq!(counting.acquired.load(Ordering::SeqCst), 2);

        host.stop().await;
        assert_eq!(counting.held.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_closed_network_gate_takes_the_transport_down_and_opening_it_rebinds() {
        let (counting, shared) = radio();
        let (_flag, foreground) = foreground_flag(true);
        let (network, network_allowed) = foreground_flag(true);
        let gate = crate::network::gate::both(foreground, network_allowed);
        let (host, mut events) = TransportHost::start(healthy_factory(), shared, gate)
            .await
            .unwrap();
        let HostEvent::Up(first) = next_host_event(&mut events).await else {
            panic!("expected the transport to come up");
        };

        network.send_replace(false);
        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Down
        ));
        assert_eq!(counting.held.load(Ordering::SeqCst), 0);

        network.send_replace(true);
        let HostEvent::Up(second) = next_host_event(&mut events).await else {
            panic!("expected the transport to rebind");
        };
        assert_eq!(first, second);
        assert_eq!(counting.held.load(Ordering::SeqCst), 1);

        host.stop().await;
    }

    #[tokio::test]
    async fn starting_while_the_network_is_closed_binds_nothing() {
        let (counting, shared) = radio();
        let (_flag, foreground) = foreground_flag(true);
        let (network, network_allowed) = foreground_flag(false);
        let gate = crate::network::gate::both(foreground, network_allowed);
        let (host, mut events) = TransportHost::start(healthy_factory(), shared, gate)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(counting.acquired.load(Ordering::SeqCst), 0);
        assert!(events.try_recv().is_err());

        network.send_replace(true);
        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Up(_)
        ));

        host.stop().await;
    }

    #[tokio::test]
    async fn starting_in_the_background_holds_nothing_until_the_app_returns() {
        let (counting, shared) = radio();
        let (flag, foreground) = foreground_flag(false);
        let (host, mut events) = TransportHost::start(healthy_factory(), shared, foreground)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(counting.acquired.load(Ordering::SeqCst), 0);
        assert!(events.try_recv().is_err());

        flag.send_replace(true);
        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Up(_)
        ));
        assert_eq!(counting.held.load(Ordering::SeqCst), 1);

        host.stop().await;
    }

    #[tokio::test]
    async fn rapid_pause_and_resume_settles_on_exactly_one_hold() {
        let (counting, shared) = radio();
        let (flag, foreground) = foreground_flag(true);
        let (host, mut events) = TransportHost::start(healthy_factory(), shared, foreground)
            .await
            .unwrap();
        for _ in 0..5 {
            flag.send_replace(false);
            flag.send_replace(true);
        }
        flag.send_replace(false);
        flag.send_replace(true);

        let mut last = HostEvent::Down;
        while let Ok(Some(event)) =
            tokio::time::timeout(Duration::from_millis(500), events.recv()).await
        {
            last = event;
        }

        assert!(matches!(last, HostEvent::Up(_)));
        assert_eq!(counting.held.load(Ordering::SeqCst), 1);

        host.stop().await;
        assert_eq!(counting.held.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_failed_start_releases_the_radio_and_the_initial_error_is_returned() {
        let (counting, shared) = radio();
        let (_flag, foreground) = foreground_flag(true);
        let factory = isolated_factory(device(7, 0), Arc::new(AtomicUsize::new(1)));

        let result = TransportHost::start(factory, shared, foreground).await;

        assert_eq!(result.err().as_deref(), Some("bind refused"));
        assert_eq!(counting.held.load(Ordering::SeqCst), 0);
        assert_eq!(counting.acquired.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_failed_rebind_is_reported_releases_the_radio_and_is_retried() {
        let (counting, shared) = radio();
        let (flag, foreground) = foreground_flag(true);
        let failures = Arc::new(AtomicUsize::new(0));
        let factory = isolated_factory(device(7, 0), Arc::clone(&failures));
        let (host, mut events) = TransportHost::start_with_retry(
            factory,
            shared,
            foreground,
            Duration::from_millis(100),
        )
        .await
        .unwrap();
        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Up(_)
        ));

        flag.send_replace(false);
        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Down
        ));
        failures.store(1, Ordering::SeqCst);
        flag.send_replace(true);

        match next_host_event(&mut events).await {
            HostEvent::Failed(message) => assert_eq!(message, "bind refused"),
            other => panic!("expected a failure, got {other:?}"),
        }
        assert_eq!(counting.held.load(Ordering::SeqCst), 0);
        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Up(_)
        ));
        assert_eq!(counting.held.load(Ordering::SeqCst), 1);

        host.stop().await;
        assert_eq!(counting.held.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_radio_that_refuses_keeps_the_transport_down() {
        let (counting, shared) = radio();
        counting.refuse.store(true, Ordering::SeqCst);
        let (_flag, foreground) = foreground_flag(true);

        let result = TransportHost::start(healthy_factory(), shared, foreground).await;

        assert_eq!(result.err().as_deref(), Some("no radio"));
    }

    #[tokio::test]
    async fn stopping_while_in_the_background_is_clean() {
        let (counting, shared) = radio();
        let (flag, foreground) = foreground_flag(true);
        let (host, mut events) = TransportHost::start(healthy_factory(), shared, foreground)
            .await
            .unwrap();
        next_host_event(&mut events).await;
        flag.send_replace(false);
        assert!(matches!(
            next_host_event(&mut events).await,
            HostEvent::Down
        ));

        host.stop().await;

        assert_eq!(counting.held.load(Ordering::SeqCst), 0);
        assert!(events.recv().await.is_none());
    }
}
