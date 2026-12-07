use iroh::EndpointId;
use sqlx::SqlitePool;

use super::config::TransportConfig;
use crate::app_meta::{read_meta, write_meta};

const CONFIG_KEY: &str = "sync_transport_config";
const KNOWN_PEERS_KEY: &str = "sync_known_peers";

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

pub async fn forget_known_peer(pool: &SqlitePool, peer: EndpointId) -> Result<(), String> {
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
}
