use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::{oneshot, watch};
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedObjectPath;
use zbus::Connection;

use super::kind::NetworkKind;

const RECONNECT_DELAY: Duration = Duration::from_secs(5);
const FIRST_READING_LIMIT: Duration = Duration::from_secs(3);
const STATE_DISCONNECTED: u32 = 20;
const NO_CONNECTION: &str = "/";

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager"
)]
trait NetworkManager {
    #[zbus(property)]
    fn primary_connection(&self) -> zbus::Result<OwnedObjectPath>;

    #[zbus(property)]
    fn active_connections(&self) -> zbus::Result<Vec<OwnedObjectPath>>;

    #[zbus(property)]
    fn state(&self) -> zbus::Result<u32>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Connection.Active",
    default_service = "org.freedesktop.NetworkManager"
)]
trait ActiveConnection {
    #[zbus(property)]
    fn type_(&self) -> zbus::Result<String>;
}

pub fn kind_of_connection_type(connection_type: &str) -> NetworkKind {
    match connection_type {
        "802-11-wireless" => NetworkKind::Wifi,
        "802-3-ethernet" => NetworkKind::Ethernet,
        "gsm" | "cdma" => NetworkKind::Cellular,
        "bluetooth" | "wimax" | "olpc-mesh" | "wpan" | "6lowpan" => NetworkKind::Other,
        _ => NetworkKind::Unknown,
    }
}

pub fn kind_under_a_tunnel(underlying: &[NetworkKind]) -> NetworkKind {
    underlying
        .iter()
        .copied()
        .find(|kind| kind.is_wifi_or_wired())
        .or_else(|| {
            underlying
                .contains(&NetworkKind::Cellular)
                .then_some(NetworkKind::Cellular)
        })
        .unwrap_or(NetworkKind::Unknown)
}

async fn connection_kind(
    connection: &Connection,
    path: &OwnedObjectPath,
) -> zbus::Result<NetworkKind> {
    let proxy = ActiveConnectionProxy::builder(connection)
        .path(path.clone())?
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    Ok(kind_of_connection_type(&proxy.type_().await?))
}

async fn read_kind(
    connection: &Connection,
    manager: &NetworkManagerProxy<'_>,
) -> zbus::Result<NetworkKind> {
    let primary = manager.primary_connection().await?;
    if primary.as_str() == NO_CONNECTION {
        let state = manager.state().await?;
        return Ok(if state <= STATE_DISCONNECTED {
            NetworkKind::Offline
        } else {
            NetworkKind::Unknown
        });
    }
    let kind = connection_kind(connection, &primary).await?;
    if kind != NetworkKind::Unknown {
        return Ok(kind);
    }
    let mut underlying = Vec::new();
    for path in manager.active_connections().await? {
        if path == primary {
            continue;
        }
        if let Ok(kind) = connection_kind(connection, &path).await {
            underlying.push(kind);
        }
    }
    Ok(kind_under_a_tunnel(&underlying))
}

type Ready = Option<oneshot::Sender<Result<(), String>>>;

fn announce(ready: &mut Ready, outcome: Result<(), String>) {
    if let Some(ready) = ready.take() {
        let _ = ready.send(outcome);
    }
}

async fn watch_once(changes: &watch::Sender<NetworkKind>, ready: &mut Ready) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let manager = NetworkManagerProxy::new(&connection).await?;
    let mut primary_changes = manager.receive_primary_connection_changed().await;
    let mut active_changes = manager.receive_active_connections_changed().await;
    let mut state_changes = manager.receive_state_changed().await;
    loop {
        let kind = read_kind(&connection, &manager).await?;
        changes.send_if_modified(|current| std::mem::replace(current, kind) != kind);
        announce(ready, Ok(()));
        let signalled = tokio::select! {
            changed = primary_changes.next() => changed.is_some(),
            changed = active_changes.next() => changed.is_some(),
            changed = state_changes.next() => changed.is_some(),
        };
        if !signalled {
            return Err(zbus::Error::Failure("NetworkManager went away".to_string()));
        }
    }
}

pub async fn start() -> Result<watch::Receiver<NetworkKind>, String> {
    let changes = watch::Sender::new(NetworkKind::Unknown);
    let receiver = changes.subscribe();
    let (ready_tx, ready_rx) = oneshot::channel();
    let mut ready = Some(ready_tx);
    tokio::spawn(async move {
        let mut seen = false;
        loop {
            let outcome = watch_once(&changes, &mut ready).await;
            seen |= ready.is_none();
            if let Err(error) = outcome {
                log::debug!("NetworkManager watch ended: {error}");
                announce(&mut ready, Err(error.to_string()));
            }
            if !seen || changes.is_closed() {
                break;
            }
            tokio::time::sleep(RECONNECT_DELAY).await;
        }
    });
    match tokio::time::timeout(FIRST_READING_LIMIT, ready_rx).await {
        Ok(Ok(Err(error))) => Err(format!("NetworkManager is not available: {error}")),
        _ => Ok(receiver),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_types_map_to_what_the_user_means_by_wifi() {
        assert_eq!(
            kind_of_connection_type("802-11-wireless"),
            NetworkKind::Wifi
        );
        assert_eq!(
            kind_of_connection_type("802-3-ethernet"),
            NetworkKind::Ethernet
        );
        assert_eq!(kind_of_connection_type("gsm"), NetworkKind::Cellular);
        assert_eq!(kind_of_connection_type("cdma"), NetworkKind::Cellular);
        assert_eq!(kind_of_connection_type("bluetooth"), NetworkKind::Other);
        assert_eq!(kind_of_connection_type("wireguard"), NetworkKind::Unknown);
        assert_eq!(kind_of_connection_type("bridge"), NetworkKind::Unknown);
    }

    #[test]
    fn a_tunnel_counts_as_the_link_it_runs_over() {
        use NetworkKind::*;
        assert_eq!(kind_under_a_tunnel(&[Wifi, Cellular]), Wifi);
        assert_eq!(kind_under_a_tunnel(&[Cellular]), Cellular);
        assert_eq!(kind_under_a_tunnel(&[Ethernet]), Ethernet);
        assert_eq!(kind_under_a_tunnel(&[]), Unknown);
        assert_eq!(kind_under_a_tunnel(&[Other]), Unknown);
    }
}
