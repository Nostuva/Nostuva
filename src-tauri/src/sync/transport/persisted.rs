use std::collections::HashMap;
use std::net::SocketAddr;

use iroh::EndpointId;
use sqlx::SqlitePool;

use super::config::TransportConfig;
use crate::app_meta::{read_meta, write_meta};

const CONFIG_KEY: &str = "sync_transport_config";
const KNOWN_PEERS_KEY: &str = "sync_known_peers";
/// Device state, scrubbed from exports: where other devices were last reached, and the port
/// this device listens on so they can reach it there again.
pub const PEER_ADDRESSES_KEY: &str = "sync_peer_addresses";
pub const LISTEN_PORT_KEY: &str = "sync_listen_port";

pub async fn load_stored_config(pool: &SqlitePool) -> Option<TransportConfig> {
    let raw = read_meta(pool, CONFIG_KEY)
        .await
        .inspect_err(|error| log::warn!("{error}"))
        .ok()??;
    serde_json::from_str(&raw)
        .inspect_err(|error| log::warn!("Stored sync transport config is unreadable: {error}"))
        .ok()
}

pub async fn save_config(pool: &SqlitePool, config: &TransportConfig) -> Result<(), String> {
    let raw = serde_json::to_string(config).map_err(|e| e.to_string())?;
    write_meta(pool, CONFIG_KEY, &raw).await
}

pub async fn load_known_peers(pool: &SqlitePool) -> Vec<EndpointId> {
    let raw = match read_meta(pool, KNOWN_PEERS_KEY).await {
        Ok(Some(raw)) => raw,
        Ok(None) => return Vec::new(),
        Err(error) => {
            log::warn!("{error}");
            return Vec::new();
        }
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .iter()
        .filter_map(|id| id.parse().ok())
        .collect()
}

pub async fn load_peer_addresses(pool: &SqlitePool) -> HashMap<EndpointId, Vec<SocketAddr>> {
    let raw = read_meta(pool, PEER_ADDRESSES_KEY)
        .await
        .inspect_err(|error| log::warn!("{error}"))
        .ok()
        .flatten()
        .unwrap_or_default();
    serde_json::from_str::<HashMap<String, Vec<SocketAddr>>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, addresses)| Some((id.parse().ok()?, addresses)))
        .collect()
}

async fn save_peer_addresses(
    pool: &SqlitePool,
    book: &HashMap<EndpointId, Vec<SocketAddr>>,
) -> Result<(), String> {
    let raw: HashMap<String, &Vec<SocketAddr>> =
        book.iter().map(|(id, addrs)| (id.to_string(), addrs)).collect();
    let raw = serde_json::to_string(&raw).map_err(|e| e.to_string())?;
    write_meta(pool, PEER_ADDRESSES_KEY, &raw).await
}

pub async fn remember_peer_addresses(
    pool: &SqlitePool,
    peer: EndpointId,
    addresses: &[SocketAddr],
) -> Result<(), String> {
    let mut book = load_peer_addresses(pool).await;
    if book.get(&peer).map(Vec::as_slice) == Some(addresses) {
        return Ok(());
    }
    book.insert(peer, addresses.to_vec());
    save_peer_addresses(pool, &book).await
}

/// Known peers with the addresses this device last reached them at.
pub async fn load_pinned_peers(pool: &SqlitePool) -> Vec<(EndpointId, Vec<SocketAddr>)> {
    let mut addresses = load_peer_addresses(pool).await;
    load_known_peers(pool)
        .await
        .into_iter()
        .map(|peer| (peer, addresses.remove(&peer).unwrap_or_default()))
        .collect()
}

pub async fn load_listen_port(pool: &SqlitePool) -> Option<u16> {
    read_meta(pool, LISTEN_PORT_KEY)
        .await
        .ok()
        .flatten()
        .and_then(|value| value.parse().ok())
}

pub async fn save_listen_port(pool: &SqlitePool, port: u16) -> Result<(), String> {
    write_meta(pool, LISTEN_PORT_KEY, &port.to_string()).await
}

pub async fn forget_known_peer(pool: &SqlitePool, peer: EndpointId) -> Result<(), String> {
    let mut book = load_peer_addresses(pool).await;
    if book.remove(&peer).is_some() {
        save_peer_addresses(pool, &book).await?;
    }
    let mut peers = load_known_peers(pool).await;
    let before = peers.len();
    peers.retain(|known| *known != peer);
    if peers.len() == before {
        return Ok(());
    }
    let ids: Vec<String> = peers.iter().map(|id| id.to_string()).collect();
    let raw = serde_json::to_string(&ids).map_err(|e| e.to_string())?;
    write_meta(pool, KNOWN_PEERS_KEY, &raw).await
}

pub async fn remember_known_peer(pool: &SqlitePool, peer: EndpointId) -> Result<(), String> {
    let mut peers = load_known_peers(pool).await;
    if peers.contains(&peer) {
        return Ok(());
    }
    peers.push(peer);
    let ids: Vec<String> = peers.iter().map(|id| id.to_string()).collect();
    let raw = serde_json::to_string(&ids).map_err(|e| e.to_string())?;
    write_meta(pool, KNOWN_PEERS_KEY, &raw).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::transport::config::RelayConfig;
    use iroh::SecretKey;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    async fn pool(dir: &tempfile::TempDir) -> SqlitePool {
        let options = SqliteConnectOptions::new()
            .filename(dir.path().join("test.db"))
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        crate::testing::apply_migrations(&pool).await;
        pool
    }

    #[test]
    fn nothing_is_stored_on_a_fresh_database() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            assert_eq!(load_stored_config(&pool).await, None);
            assert!(load_known_peers(&pool).await.is_empty());
        });
    }

    #[test]
    fn saved_relay_config_is_read_back() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            let config = TransportConfig {
                relay: RelayConfig::single("https://sync.example.org"),
            };
            save_config(&pool, &config).await.unwrap();
            assert_eq!(load_stored_config(&pool).await, Some(config.clone()));
            let replacement = TransportConfig {
                relay: RelayConfig::Disabled,
            };
            save_config(&pool, &replacement).await.unwrap();
            assert_eq!(load_stored_config(&pool).await, Some(replacement));
        });
    }

    #[test]
    fn unreadable_stored_config_falls_back_to_the_default() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            write_meta(&pool, CONFIG_KEY, "{not json").await.unwrap();
            assert_eq!(load_stored_config(&pool).await, None);
        });
    }

    #[test]
    fn known_peers_are_stored_once_and_survive_a_reload() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            let first = SecretKey::generate().public();
            let second = SecretKey::generate().public();
            remember_known_peer(&pool, first).await.unwrap();
            remember_known_peer(&pool, first).await.unwrap();
            remember_known_peer(&pool, second).await.unwrap();
            assert_eq!(load_known_peers(&pool).await, vec![first, second]);
        });
    }

    #[test]
    fn peer_addresses_are_kept_per_peer_and_forgotten_with_it() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            let tailscale: SocketAddr = "100.64.0.7:41641".parse().unwrap();
            let peer = SecretKey::generate().public();
            remember_known_peer(&pool, peer).await.unwrap();
            remember_peer_addresses(&pool, peer, &[tailscale]).await.unwrap();
            assert_eq!(load_pinned_peers(&pool).await, vec![(peer, vec![tailscale])]);
            forget_known_peer(&pool, peer).await.unwrap();
            assert!(load_peer_addresses(&pool).await.is_empty());
            assert!(load_pinned_peers(&pool).await.is_empty());
        });
    }
}
