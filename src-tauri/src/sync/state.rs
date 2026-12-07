use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use super::engine::SyncEngine;
use super::transport::connection_kind::ConnectionKind;

/// Tauri managed state for the sync lifecycle.
pub struct SyncManagedState {
    pub engine: Mutex<Option<SyncEngine>>,
}

impl SyncManagedState {
    pub fn new() -> Self {
        Self {
            engine: Mutex::new(None),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerConnectionStatus {
    pub device_index: u32,
    pub path: Option<ConnectionKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncProgress {
    pub done: u32,
    pub total: u32,
}

/// Serializable sync status exposed to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusResponse {
    /// "stopped" | "connecting" | "paused" | "offline" | "syncing" | "idle" | "error"
    pub state: String,
    /// Moves only after a pull finished with every acknowledgement durable.
    pub last_synced_at: Option<i64>,
    pub pending_count: u64,
    pub conflict_count: u32,
    pub progress: Option<SyncProgress>,
    pub connected_peers: Vec<String>,
    pub peer_connections: Vec<PeerConnectionStatus>,
    pub roster_revision: u64,
    pub has_known_peers: bool,
    pub error: Option<String>,
}

impl Default for SyncStatusResponse {
    fn default() -> Self {
        Self {
            state: "stopped".to_string(),
            last_synced_at: None,
            pending_count: 0,
            conflict_count: 0,
            progress: None,
            connected_peers: Vec::new(),
            peer_connections: Vec::new(),
            roster_revision: 0,
            has_known_peers: false,
            error: None,
        }
    }
}
