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

/// A device whose handshake failed because it belongs to another account.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectedPeer {
    pub endpoint: String,
    pub account_mismatch: bool,
    pub at: i64,
}

/// The first sync with a device waits because no safety copy could be taken.
/// `reason` is "no_room" or "failed".
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyCopyQuestion {
    pub device_pub_hex: String,
    pub device_name: String,
    pub reason: String,
    pub needed_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
    pub detail: Option<String>,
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
    pub rejected_peer: Option<RejectedPeer>,
    pub safety_copy: Option<SafetyCopyQuestion>,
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
            rejected_peer: None,
            safety_copy: None,
        }
    }
}
