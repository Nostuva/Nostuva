use std::collections::HashMap;
use std::sync::Arc;

use iroh::EndpointId;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, watch, Mutex, Notify, RwLock};

use crate::commands::sync::within_secret_store_timeout;
use crate::db;
use crate::network::{gate, policy::NetworkPolicy};
use crate::secrets;
use crate::sync::devices;
use crate::sync::exchange::{
    collect_garbage, peer_identity, pull_from_peer, serve_connection, GarbagePolicy, PeerIdentity,
    PullObserver, PullProgress, PullReport, SyncContext,
};
use crate::sync::first_backup;
use crate::sync::foreground::AppForeground;
use crate::sync::preferences;
use crate::sync::protocol::DeviceProfile;
use crate::sync::session_vaults::SessionVaults;
use crate::sync::state::{PeerConnectionStatus, SyncProgress, SyncStatusResponse};
use crate::sync::transport::config::TransportConfig;
use crate::sync::transport::endpoint_key::load_or_create_endpoint_key;
use crate::sync::transport::handshake::{AuthenticatedConnection, HandshakeLimits};
use crate::sync::transport::host::{HostEvent, StartedTransport, TransportFactory, TransportHost};
use crate::sync::transport::iroh_transport::{IrohTransport, TransportEvent};
use crate::sync::transport::local_identity::load_sync_credentials;
use crate::sync::transport::persisted;
use crate::sync::transport::radio::{check_platform_ready, platform_radio};
use crate::sync::transport::roster::PeerRoster;
use crate::sync::versions::DeviceId;
use crate::vault_conflicts::refresh_unlocked_reporting;
use crate::vault_session::SESSIONS;
use crate::vectors::VectorIndex;

pub const DEFAULT_CYCLE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
const CLOSE_REMOVED_DEVICE: u32 = 0x4e04;
pub const DISCOVERY_GRACE: std::time::Duration = std::time::Duration::from_secs(12);
const PAUSED: &str = "paused";

pub async fn count_unsynced_resources(pool: &SqlitePool) -> Result<u64, String> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sync_resource_versions WHERE is_dirty = 1")
            .fetch_one(pool)
            .await
            .map_err(|e| format!("Failed to count unsynced changes: {e}"))?;
    Ok(count as u64)
}

pub async fn count_open_conflicts(pool: &SqlitePool) -> Result<u32, String> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sync_conflicts WHERE status = 'open'")
            .fetch_one(pool)
            .await
            .map_err(|e| format!("Failed to count conflicts: {e}"))?;
    Ok(count as u32)
}

pub async fn local_device_id(pool: &SqlitePool) -> Result<DeviceId, String> {
    let public_key: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT device_pub FROM device_identity WHERE id = 1")
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Failed to read the device identity: {e}"))?;
    let public_key = public_key.ok_or("No device identity found")?;
    DeviceId::parse(&hex::encode(public_key)).map_err(|e| e.to_string())
}

pub trait EngineHost: Send + Sync + 'static {
    fn status_changed(&self, status: &SyncStatusResponse);
    fn data_applied(&self);
    fn memories_removed(&self, memory_ids: &[String]);
    fn peer_rejected(&self, _endpoint: &str, _account_mismatch: bool, _reason: &str) {}
}

struct TauriHost {
    app: AppHandle,
}

impl EngineHost for TauriHost {
    fn status_changed(&self, status: &SyncStatusResponse) {
        let _ = self.app.emit("sync:status", status.clone());
    }

    fn data_applied(&self) {
        let _ = self.app.emit("sync:applied", ());
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            crate::scheduler::sync_os_alarms(&app).await;
            refresh_unlocked_spaces(&app).await;
            let _ = app.emit("sync:conflicts", ());
        });
    }

    fn memories_removed(&self, memory_ids: &[String]) {
        let Some(vectors) = self.app.try_state::<VectorIndex>() else {
            return;
        };
        for memory_id in memory_ids {
            if let Err(error) = vectors.remove_memory(memory_id) {
                log::warn!("Could not drop {memory_id} from the search index: {error}");
            }
        }
    }
}

async fn refresh_unlocked_spaces(app: &AppHandle) {
    let Ok(pool) = db::get_pool(app) else {
        return;
    };
    let Ok(device) = local_device_id(&pool).await else {
        return;
    };
    match refresh_unlocked_reporting(&pool, &device, &SESSIONS).await {
        Ok(refreshed) if !refreshed.retired.is_empty() => {
            let mut ids = Vec::with_capacity(refreshed.retired.len());
            for key in &refreshed.retired {
                let found =
                    crate::commands::spaces::vault_commands::salvage_on_this_device(app, key).await;
                if found.waiting > 0 {
                    let _ = app.emit("vault:retired-match", found);
                }
                ids.push(key.space_id().to_hex());
            }
            let _ = app.emit("vault:retired", ids);
        }
        Ok(_) => {}
        Err(error) => {
            log::warn!("Could not look for conflicts in unlocked spaces after a sync: {error}")
        }
    }
}

struct PeerLink {
    connection: AuthenticatedConnection,
    identity: PeerIdentity,
}

type Links = Arc<Mutex<HashMap<EndpointId, PeerLink>>>;

pub struct SyncEngine {
    status: Arc<RwLock<SyncStatusResponse>>,
    shutdown_tx: watch::Sender<bool>,
    notify: Arc<Notify>,
    stopped: watch::Receiver<bool>,
    shared: Arc<Shared>,
    host: Arc<TransportHost>,
}

struct Shared {
    host: Arc<dyn EngineHost>,
    context: SyncContext,
    status: Arc<RwLock<SyncStatusResponse>>,
    links: Links,
    cycle_lock: Mutex<()>,
    started_at: std::time::Instant,
    network_allowed: Option<watch::Receiver<bool>>,
}

struct StatusObserver {
    host: Arc<dyn EngineHost>,
    status: Arc<RwLock<SyncStatusResponse>>,
}

impl PullObserver for StatusObserver {
    fn progress(&self, progress: PullProgress) {
        let Ok(mut current) = self.status.try_write() else {
            return;
        };
        if current.state != "syncing" {
            return;
        }
        current.progress = Some(SyncProgress {
            done: progress.done,
            total: progress.total,
        });
        self.host.status_changed(&current);
    }

    fn roster_changed(&self) {
        let (host, status) = (self.host.clone(), self.status.clone());
        tokio::spawn(async move {
            let mut current = status.write().await;
            current.roster_revision += 1;
            host.status_changed(&current);
        });
    }
}

fn production_factory(app: AppHandle) -> TransportFactory {
    Arc::new(move || {
        let app = app.clone();
        Box::pin(async move { start_transport(&app).await })
    })
}

async fn start_transport(app: &AppHandle) -> Result<StartedTransport, String> {
    check_platform_ready()?;
    let pool = db::get_pool(app)?;
    let store = secrets::app_store(app)?;
    let identity_pool = pool.clone();
    let (endpoint_key, credentials) = within_secret_store_timeout(async move {
        let endpoint_key = load_or_create_endpoint_key(store.as_ref())?;
        let credentials =
            load_sync_credentials(&identity_pool, store.as_ref(), &endpoint_key).await?;
        Ok::<_, String>((endpoint_key, credentials))
    })
    .await
    .ok_or("The system keyring didn't answer in time. Unlock it and try again.")??;
    let config = TransportConfig::from_environment(persisted::load_stored_config(&pool).await);
    let (transport, events) = IrohTransport::start(
        &config,
        endpoint_key,
        credentials,
        HandshakeLimits::default(),
    )
    .await
    .map_err(|e| e.to_string())?;
    transport.pin_peers(persisted::load_known_peers(&pool).await);
    Ok((transport, events))
}

async fn build_context(app: &AppHandle) -> Result<SyncContext, String> {
    let pool = db::get_pool(app)?;
    let device = local_device_id(&pool).await?;
    let context = SyncContext::new(pool.clone(), device, db::get_attachments_dir(app)?)
        .with_vault(Arc::new(SessionVaults::new(&SESSIONS)));
    Ok(match local_profile(&pool).await? {
        Some(profile) => context.with_profile(profile),
        None => context,
    })
}

async fn local_profile(pool: &SqlitePool) -> Result<Option<DeviceProfile>, String> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT device_name, device_platform FROM device_identity WHERE id = 1")
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Failed to read the device name: {e}"))?;
    Ok(row.map(|(name, platform)| DeviceProfile { name, platform }))
}

impl Shared {
    async fn publish(&self, change: impl FnOnce(&mut SyncStatusResponse)) {
        let mut current = self.status.write().await;
        change(&mut current);
        if let Ok(count) = count_unsynced_resources(&self.context.pool).await {
            current.pending_count = count;
        }
        if let Ok(count) = count_open_conflicts(&self.context.pool).await {
            current.conflict_count = count;
        }
        self.host.status_changed(&current);
    }

    async fn peers_changed(&self, roster: &PeerRoster<EndpointId>) {
        let labels = roster.labels();
        let connections = roster
            .connections()
            .into_iter()
            .map(|(device_index, path)| PeerConnectionStatus { device_index, path })
            .collect();
        self.publish(|status| {
            status.connected_peers = labels;
            status.peer_connections = connections;
        })
        .await;
    }

    async fn pull_all(&self) {
        let _serial = self.cycle_lock.lock().await;
        let links: Vec<(PeerIdentity, AuthenticatedConnection)> = self
            .links
            .lock()
            .await
            .values()
            .map(|link| (link.identity.clone(), link.connection.clone()))
            .collect();
        if links.is_empty() {
            self.publish_unreachable().await;
            return;
        }
        self.publish(|status| {
            status.state = "syncing".to_string();
            status.progress = None;
        })
        .await;
        let mut failure: Option<String> = None;
        let mut incomplete: Option<String> = None;
        for (identity, connection) in links {
            match pull_from_peer(&self.context, connection.connection(), &identity).await {
                Ok(report) => {
                    self.absorb(&report);
                    self.collect_garbage_after(&report).await;
                    if !report.is_complete() && incomplete.is_none() {
                        incomplete = Some(describe_rejections(&report));
                    }
                }
                Err(error) => {
                    log::warn!("Sync with {} failed: {error}", identity.device.as_str());
                    failure.get_or_insert_with(|| error.to_string());
                }
            }
        }
        let now = now_millis();
        let succeeded = failure.is_none() && incomplete.is_none();
        if succeeded {
            preferences::save_last_synced_at(&self.context.pool, now).await;
        }
        let paused = self.paused_for_network();
        self.publish(|status| {
            status.progress = None;
            if paused {
                status.state = PAUSED.to_string();
                status.error = None;
                return;
            }
            match (failure, incomplete) {
                (Some(message), _) | (None, Some(message)) => {
                    status.state = "error".to_string();
                    status.error = Some(message);
                }
                (None, None) => {
                    status.state = "idle".to_string();
                    status.error = None;
                    status.last_synced_at = Some(now);
                }
            }
        })
        .await;
    }

    fn paused_for_network(&self) -> bool {
        self.network_allowed
            .as_ref()
            .is_some_and(|allowed| !*allowed.borrow())
    }

    async fn publish_unreachable(&self) {
        let searching = self.started_at.elapsed() < DISCOVERY_GRACE;
        let paused = self.paused_for_network();
        let has_known_peers = !persisted::load_known_peers(&self.context.pool)
            .await
            .is_empty();
        self.publish(|status| {
            status.has_known_peers = has_known_peers;
            if paused {
                status.progress = None;
                status.error = None;
                status.state = PAUSED.to_string();
                return;
            }
            if matches!(status.state.as_str(), "error" | "syncing" | "stopped") {
                return;
            }
            status.progress = None;
            status.state = if searching { "connecting" } else { "offline" }.to_string();
        })
        .await;
    }

    async fn collect_garbage_after(&self, report: &PullReport) {
        if !report.changed_local_data() && report.is_complete() {
            return;
        }
        match collect_garbage(&self.context, &GarbagePolicy::default()).await {
            Ok(collected) => log::info!("Sync garbage collection: {collected:?}"),
            Err(error) => log::warn!("Sync garbage collection failed: {error}"),
        }
    }

    fn absorb(&self, report: &PullReport) {
        self.host.memories_removed(&report.deleted_memories);
        if report.changed_local_data() || !report.deleted_memories.is_empty() {
            self.host.data_applied();
        }
    }
}

fn describe_rejections(report: &PullReport) -> String {
    if report.plain_held_back {
        return "A protected space couldn't be synced with this device, so other changes from it wait. Nostuva keeps trying.".to_string();
    }
    let first = report
        .rejected
        .first()
        .map(|rejection| format!("{}: {}", rejection.what, rejection.reason))
        .unwrap_or_else(|| "a protected space could not be reconciled".to_string());
    format!(
        "{} items could not be synced. {first}",
        report
            .rejected
            .len()
            .max(report.descriptor_mismatches.len())
    )
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

async fn remember_peer(pool: &SqlitePool, peer: EndpointId) {
    if let Err(error) = persisted::remember_known_peer(pool, peer).await {
        log::warn!("Could not remember sync peer {}: {error}", peer.fmt_short());
    }
}

async fn refuse_removed_peer(
    shared: &Shared,
    host: &TransportHost,
    connection: &AuthenticatedConnection,
) {
    let endpoint_id = connection.peer().endpoint_id;
    log::info!(
        "Closing sync peer {}: the device was removed here",
        endpoint_id.fmt_short()
    );
    connection
        .connection()
        .close(CLOSE_REMOVED_DEVICE.into(), b"removed");
    host.unpin_peer(&endpoint_id);
    if let Err(error) = persisted::forget_known_peer(&shared.context.pool, endpoint_id).await {
        log::warn!(
            "Could not forget sync peer {}: {error}",
            endpoint_id.fmt_short()
        );
    }
}

async fn track_peers(
    shared: Arc<Shared>,
    host: Arc<TransportHost>,
    notify: Arc<Notify>,
    mut events: mpsc::Receiver<HostEvent>,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut roster = PeerRoster::new();
    let mut network = shared.network_allowed.clone();
    if shared.paused_for_network() {
        shared.publish_unreachable().await;
    }
    loop {
        let event = tokio::select! {
            event = events.recv() => event,
            _ = shutdown.changed() => None,
            _ = network_changed(&mut network) => {
                follow_network_change(&shared).await;
                continue;
            }
        };
        let Some(event) = event else { break };
        match event {
            HostEvent::Up(endpoint_id) => {
                log::info!("Sync transport up as {}", endpoint_id.fmt_short());
                resume_from_pause(&shared).await;
            }
            HostEvent::Down => {
                log::info!("Sync transport down");
                shared.links.lock().await.clear();
                if roster.clear() {
                    shared.peers_changed(&roster).await;
                }
                shared.publish_unreachable().await;
            }
            HostEvent::Failed(reason) => log::warn!("Sync transport unavailable: {reason}"),
            HostEvent::Transport(event) => {
                track_transport_event(&shared, &host, &notify, &mut roster, event).await
            }
        }
    }
}

async fn network_changed(network: &mut Option<watch::Receiver<bool>>) {
    if let Some(allowed) = network {
        if allowed.changed().await.is_ok() {
            return;
        }
    }
    std::future::pending().await
}

async fn follow_network_change(shared: &Arc<Shared>) {
    if shared.paused_for_network() {
        log::info!("Sync paused: not on Wi-Fi");
        shared.publish_unreachable().await;
    } else {
        log::info!("Sync may use this network again");
        resume_from_pause(shared).await;
    }
}

async fn resume_from_pause(shared: &Arc<Shared>) {
    if shared.status.read().await.state != PAUSED {
        return;
    }
    shared
        .publish(|status| status.state = "connecting".to_string())
        .await;
    let grace = shared.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(DISCOVERY_GRACE).await;
        if grace.links.lock().await.is_empty() {
            grace.publish_unreachable().await;
        }
    });
}

async fn track_transport_event(
    shared: &Arc<Shared>,
    host: &Arc<TransportHost>,
    notify: &Arc<Notify>,
    roster: &mut PeerRoster<EndpointId>,
    event: TransportEvent,
) {
    match event {
        TransportEvent::Discovered(peer) => {
            log::info!("Sync discovered {} nearby", peer.fmt_short())
        }
        TransportEvent::Connected(connection) => {
            let verified = *connection.peer();
            log::info!(
                "Sync peer connected: device {} ({})",
                verified.device_index,
                verified.endpoint_id.fmt_short()
            );
            if devices::is_removed(&shared.context.pool, &verified.device_pub).await {
                refuse_removed_peer(shared, host, &connection).await;
                return;
            }
            match devices::note_authenticated_peer(
                &shared.context.pool,
                verified.device_index,
                &verified.device_pub,
            )
            .await
            {
                Ok(true) => shared.publish(|status| status.roster_revision += 1).await,
                Ok(false) => {}
                Err(error) => log::warn!("Could not remember the sync device: {error}"),
            }
            match peer_identity(&verified) {
                Ok(identity) => {
                    shared.links.lock().await.insert(
                        verified.endpoint_id,
                        PeerLink {
                            connection: connection.clone(),
                            identity: identity.clone(),
                        },
                    );
                    tokio::spawn(serve_connection(
                        Arc::new(shared.context.clone()),
                        connection.connection().clone(),
                        identity,
                    ));
                    notify.notify_one();
                }
                Err(error) => log::warn!("Sync peer has an unusable identity: {error}"),
            }
            roster.connected(verified.endpoint_id, verified.device_index);
            shared.peers_changed(roster).await;
            remember_peer(&shared.context.pool, verified.endpoint_id).await;
        }
        TransportEvent::PathChanged { endpoint_id, kind } => {
            if roster.path_changed(&endpoint_id, kind) {
                shared.peers_changed(roster).await;
            }
        }
        TransportEvent::Disconnected(peer) => {
            shared.links.lock().await.remove(&peer);
            if roster.disconnected(&peer) {
                shared.peers_changed(roster).await;
            }
            if shared.links.lock().await.is_empty() {
                shared.publish_unreachable().await;
            }
        }
        TransportEvent::Rejected {
            endpoint_id,
            account_mismatch,
            reason,
        } => {
            log::warn!(
                "Sync peer {} not accepted (other account: {account_mismatch}): {reason}",
                endpoint_id.fmt_short()
            );
            shared.host.peer_rejected(
                &endpoint_id.fmt_short().to_string(),
                account_mismatch,
                &reason,
            );
        }
    }
}

impl SyncEngine {
    pub async fn start(app: AppHandle) -> Result<Self, String> {
        let config = app.path().app_config_dir().map_err(|e| e.to_string())?;
        first_backup::gate::require_ready(&db::get_pool(&app)?, &config).await?;
        let context = build_context(&app).await?;
        let foreground = app.state::<AppForeground>().subscribe();
        let network_allowed = app
            .try_state::<Arc<NetworkPolicy>>()
            .map(|policy| policy.subscribe_allowed());
        let transport_gate = match &network_allowed {
            Some(allowed) => gate::both(foreground, allowed.clone()),
            None => foreground,
        };
        let (transport_host, transport_events) = TransportHost::start(
            production_factory(app.clone()),
            platform_radio(),
            transport_gate,
        )
        .await?;
        Ok(Self::start_with(
            Arc::new(TauriHost { app }),
            context,
            transport_host,
            transport_events,
            DEFAULT_CYCLE_INTERVAL,
            network_allowed,
        ))
    }

    pub fn start_with(
        host: Arc<dyn EngineHost>,
        context: SyncContext,
        transport_host: TransportHost,
        transport_events: mpsc::Receiver<HostEvent>,
        cycle_interval: std::time::Duration,
        network_allowed: Option<watch::Receiver<bool>>,
    ) -> Self {
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let notify = Arc::new(Notify::new());
        let status = Arc::new(RwLock::new(SyncStatusResponse {
            state: "connecting".to_string(),
            ..Default::default()
        }));
        let context = context.with_observer(Arc::new(StatusObserver {
            host: host.clone(),
            status: status.clone(),
        }));
        let transport_host = Arc::new(transport_host);
        let (stopped_tx, stopped_rx) = watch::channel(false);
        let shared = Arc::new(Shared {
            host,
            context,
            status: status.clone(),
            links: Arc::new(Mutex::new(HashMap::new())),
            cycle_lock: Mutex::new(()),
            started_at: std::time::Instant::now(),
            network_allowed,
        });
        let grace = shared.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(DISCOVERY_GRACE).await;
            if grace.links.lock().await.is_empty() {
                grace.publish_unreachable().await;
            }
        });
        tauri::async_runtime::spawn(track_peers(
            shared.clone(),
            transport_host.clone(),
            notify.clone(),
            transport_events,
            shutdown_rx.clone(),
        ));

        let loop_notify = notify.clone();
        let mut loop_shutdown = shutdown_rx;
        let loop_host = transport_host.clone();
        let loop_shared = shared.clone();
        tauri::async_runtime::spawn(async move {
            let (shared, transport_host) = (loop_shared, loop_host);
            log::info!("Sync engine started");
            if let Some(at) = preferences::load_last_synced_at(&shared.context.pool).await {
                shared
                    .publish(|status| status.last_synced_at = Some(at))
                    .await;
            }
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(cycle_interval) => {},
                    _ = loop_notify.notified() => {},
                    _ = loop_shutdown.changed() => {},
                }
                if *loop_shutdown.borrow() {
                    log::info!("Sync engine shutting down");
                    break;
                }
                tokio::select! {
                    _ = shared.pull_all() => {},
                    _ = loop_shutdown.changed() => {
                        log::info!("Sync engine shutting down during a pull");
                        break;
                    }
                }
            }
            transport_host.stop().await;
            shared.links.lock().await.clear();
            shared
                .publish(|status| {
                    status.state = "stopped".to_string();
                    status.connected_peers.clear();
                    status.peer_connections.clear();
                    status.progress = None;
                })
                .await;
            let _ = stopped_tx.send(true);
        });

        log::info!("Sync engine initialized");
        SyncEngine {
            status,
            shutdown_tx,
            notify,
            stopped: stopped_rx,
            shared,
            host: transport_host,
        }
    }

    pub fn trigger(&self) {
        self.notify.notify_one();
    }

    pub fn stop(&self) {
        let _ = self.shutdown_tx.send(true);
    }

    pub async fn disconnect_device(&self, device: &DeviceId) {
        let doomed: Vec<AuthenticatedConnection> = self
            .shared
            .links
            .lock()
            .await
            .values()
            .filter(|link| &link.identity.device == device)
            .map(|link| link.connection.clone())
            .collect();
        for connection in doomed {
            refuse_removed_peer(&self.shared, &self.host, &connection).await;
        }
    }

    pub async fn wait_stopped(&self, limit: std::time::Duration) {
        let mut stopped = self.stopped.clone();
        let _ = tokio::time::timeout(limit, stopped.wait_for(|done| *done)).await;
    }

    pub async fn status(&self) -> SyncStatusResponse {
        self.status.read().await.clone()
    }
}
