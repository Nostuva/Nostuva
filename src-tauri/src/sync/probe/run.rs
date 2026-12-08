use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iroh::{EndpointAddr, EndpointId};
use serde_json::{json, Value};

use super::args::Args;
use super::identity::{load, ProbeIdentity};
use super::library::open;
use super::output;
use super::sessions::PasswordSessions;
use crate::sync::engine::{EngineHost, SyncEngine};
use crate::sync::exchange::{FaultPoint, Faults, HostDisk, SyncContext};
use crate::sync::protocol::{Formats, ProtocolError};
use crate::sync::state::SyncStatusResponse;
use crate::sync::transport::config::{RelayConfig, TransportConfig};
use crate::sync::transport::handshake::HandshakeLimits;
use crate::sync::transport::host::{StartedTransport, TransportFactory, TransportHost};
use crate::sync::transport::iroh_transport::{DiscoveryMode, IrohTransport, TransportOptions};
use crate::sync::transport::radio::{check_platform_ready, platform_radio};
use crate::sync::versions::DeviceId;

struct EventHost {
    protected: Option<(Arc<PasswordSessions>, DeviceId)>,
}

impl EngineHost for EventHost {
    fn status_changed(&self, status: &SyncStatusResponse) {
        let mut fields = serde_json::to_value(status).unwrap_or(Value::Null);
        if let Some(object) = fields.as_object_mut() {
            object.insert("event".to_string(), "status".into());
        }
        output::event(fields);
    }

    fn data_applied(&self) {
        output::event(json!({"event": "applied"}));
        if let Some((sessions, device)) = self.protected.clone() {
            tauri::async_runtime::spawn(async move { sessions.after_sync(&device).await });
        }
    }

    fn memories_removed(&self, memory_ids: &[String]) {
        output::event(json!({"event": "removed", "ids": memory_ids}));
    }

    fn peer_rejected(&self, endpoint: &str, account_mismatch: bool, reason: &str) {
        output::event(json!({
            "event": "peer-rejected",
            "endpoint": endpoint,
            "accountMismatch": account_mismatch,
            "reason": reason,
        }));
    }
}

struct KillAt(FaultPoint);

impl KillAt {
    fn parse(text: &str) -> Result<Self, String> {
        let point = match text {
            "files-published" => FaultPoint::FilesPublished,
            "before-commit" => FaultPoint::BeforeCommit,
            "after-commit" => FaultPoint::AfterCommit,
            "after-ack" => FaultPoint::AfterAck,
            other => match other.strip_prefix("chunk:").and_then(|n| n.parse().ok()) {
                Some(total) => FaultPoint::ChunkReceived { total },
                None => return Err(format!("unknown fault point {other:?}")),
            },
        };
        Ok(Self(point))
    }
}

impl Faults for KillAt {
    fn reached(&self, point: FaultPoint) -> Result<(), ProtocolError> {
        let hit = match (&self.0, &point) {
            (FaultPoint::ChunkReceived { total: wanted }, FaultPoint::ChunkReceived { total }) => {
                total >= wanted
            }
            (wanted, seen) => wanted == seen,
        };
        if hit {
            output::event(json!({"event": "killed", "at": format!("{point:?}")}));
            let _ = std::process::Command::new("kill")
                .args(["-9", &std::process::id().to_string()])
                .status();
            std::thread::sleep(Duration::from_secs(30));
        }
        Ok(())
    }
}

fn read_peer_address(path: &std::path::Path, timeout: Duration) -> Result<EndpointAddr, String> {
    let started = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                let id: EndpointId = value["id"]
                    .as_str()
                    .ok_or("peer file has no id")?
                    .parse()
                    .map_err(|e| format!("peer id: {e}"))?;
                let port = value["port"].as_u64().ok_or("peer file has no port")? as u16;
                return Ok(EndpointAddr::new(id)
                    .with_ip_addr(SocketAddr::from((Ipv4Addr::LOCALHOST, port))));
            }
        }
        if started.elapsed() > timeout {
            return Err(format!("no peer address in {}", path.display()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn parse_dial_target(text: &str) -> Result<EndpointAddr, String> {
    let (id, address) = text
        .split_once('@')
        .ok_or("--dial-addr must look like <endpoint id>@<ip>:<port>")?;
    let id: EndpointId = id.parse().map_err(|e| format!("endpoint id: {e}"))?;
    let address: SocketAddr = address.parse().map_err(|e| format!("address: {e}"))?;
    Ok(EndpointAddr::new(id).with_ip_addr(address))
}

struct Wiring {
    identity: ProbeIdentity,
    config: TransportConfig,
    options: TransportOptions,
    addr_out: PathBuf,
    dial_file: Option<PathBuf>,
    dial_target: Option<EndpointAddr>,
    pinned: Vec<EndpointId>,
}

fn factory_for(wiring: Wiring) -> TransportFactory {
    let wiring = Arc::new(wiring);
    Arc::new(move || {
        let wiring = Arc::clone(&wiring);
        Box::pin(async move { start_bound_transport(&wiring).await })
    })
}

async fn start_bound_transport(wiring: &Wiring) -> Result<StartedTransport, String> {
    check_platform_ready()?;
    let (transport, events) = IrohTransport::start_with(
        &wiring.config,
        wiring.identity.endpoint_key.clone(),
        wiring.identity.credentials.clone(),
        HandshakeLimits::default(),
        wiring.options,
    )
    .await
    .map_err(|e| e.to_string())?;
    let port = transport
        .bound_sockets()
        .iter()
        .map(|socket| socket.port())
        .next();
    let address = json!({"id": transport.endpoint_id().to_string(), "port": port});
    std::fs::write(&wiring.addr_out, address.to_string()).map_err(|e| e.to_string())?;
    output::event(json!({
        "event": "listening",
        "device": wiring.identity.device.as_str(),
        "endpoint": transport.endpoint_id().to_string(),
        "port": port,
    }));
    transport.pin_peers(wiring.pinned.iter().copied());
    if let Some(target) = &wiring.dial_target {
        transport.dial(target.clone()).await;
    }
    if let Some(file) = wiring.dial_file.clone() {
        let target =
            tokio::task::spawn_blocking(move || read_peer_address(&file, Duration::from_secs(30)))
                .await
                .map_err(|e| e.to_string())??;
        transport.dial(target).await;
    }
    Ok((transport, events))
}

fn wiring_from(args: &Args, dir: &std::path::Path) -> Result<Wiring, String> {
    let relay = match args.optional("relay-url") {
        Some(url) => RelayConfig::single(url),
        None => RelayConfig::default(),
    };
    let discovery = if args.optional("discovery").is_some() {
        DiscoveryMode::Mdns
    } else {
        DiscoveryMode::Disabled
    };
    let pinned = args
        .optional("pin")
        .map(|list| {
            list.split(',')
                .filter(|id| !id.is_empty())
                .map(|id| id.parse::<EndpointId>().map_err(|e| format!("--pin: {e}")))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?
        .unwrap_or_default();
    Ok(Wiring {
        identity: load(args, dir)?,
        config: TransportConfig { relay },
        options: TransportOptions {
            discovery,
            direct_paths: args.optional("relay-only").is_none(),
            port: None,
        },
        addr_out: args.path("addr-out")?,
        dial_file: args.optional("dial").map(PathBuf::from),
        dial_target: args
            .optional("dial-addr")
            .map(parse_dial_target)
            .transpose()?,
        pinned,
    })
}

fn formats_from(args: &Args) -> Result<Formats, String> {
    let mut formats = Formats::current();
    if let Some(extra) = args.optional("future-aggregate-format") {
        let extra: u32 = extra
            .parse()
            .map_err(|_| "--future-aggregate-format must be a number".to_string())?;
        formats.aggregate += extra;
    }
    Ok(formats)
}

pub async fn run(args: &Args) -> Result<Value, String> {
    let dir = args.path("dir")?;
    let pool = open(&dir).await?;
    let wiring = wiring_from(args, &dir)?;
    let mut context = SyncContext::new(
        pool.clone(),
        wiring.identity.device.clone(),
        dir.join("attachments"),
    )
    .with_idle_timeout(Duration::from_secs(20))
    .with_formats(formats_from(args)?);
    if let Some(reserve) = args.optional("disk-reserve-mib") {
        let reserve: u64 = reserve
            .parse()
            .map_err(|_| "--disk-reserve-mib must be a number".to_string())?;
        context = context.with_disk(Arc::new(HostDisk), reserve * 1024 * 1024);
    }
    if let Some(point) = args.optional("kill-at") {
        context = context.with_faults(Arc::new(KillAt::parse(point)?));
    }
    let mut protected = None;
    if let Some(password) = args.optional("unlock") {
        let sessions = Arc::new(PasswordSessions::new(pool.clone(), password.to_string()));
        sessions.after_sync(&wiring.identity.device).await;
        protected = Some((Arc::clone(&sessions), wiring.identity.device.clone()));
        context = context.with_vault(sessions);
    }
    let (host, events) =
        TransportHost::start(factory_for(wiring), platform_radio(), output::foreground()).await?;
    let cycle = Duration::from_millis(args.number("cycle-ms", 1_000)?);
    let engine = SyncEngine::start_with(
        Arc::new(EventHost { protected }),
        context,
        host,
        events,
        cycle,
        None,
        None,
    );

    let stop_file = args.path("stop-file")?;
    let deadline = Instant::now() + Duration::from_secs(args.number("max-secs", 120)?);
    while !stop_file.exists() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    engine.stop();
    engine.wait_stopped(Duration::from_secs(5)).await;
    pool.close().await;
    output::event(json!({"event": "stopped"}));
    Ok(json!({"stopped": true}))
}
