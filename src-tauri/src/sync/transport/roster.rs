use std::collections::HashMap;
use std::hash::Hash;

use super::connection_kind::ConnectionKind;

struct RosterEntry {
    device_index: u32,
    kind: Option<ConnectionKind>,
}

pub struct PeerRoster<K> {
    peers: HashMap<K, RosterEntry>,
}

fn device_label(device_index: u32) -> String {
    format!("Device {device_index}")
}

impl<K: Hash + Eq> PeerRoster<K> {
    pub fn new() -> Self {
        Self {
            peers: HashMap::new(),
        }
    }

    pub fn connected(&mut self, peer: K, device_index: u32) {
        self.peers.insert(
            peer,
            RosterEntry {
                device_index,
                kind: None,
            },
        );
    }

    pub fn path_changed(&mut self, peer: &K, kind: ConnectionKind) -> bool {
        match self.peers.get_mut(peer) {
            Some(entry) if entry.kind != Some(kind) => {
                entry.kind = Some(kind);
                true
            }
            _ => false,
        }
    }

    pub fn disconnected(&mut self, peer: &K) -> bool {
        self.peers.remove(peer).is_some()
    }

    pub fn clear(&mut self) -> bool {
        let had_peers = !self.peers.is_empty();
        self.peers.clear();
        had_peers
    }

    pub fn labels(&self) -> Vec<String> {
        self.sorted_entries()
            .into_iter()
            .map(|entry| device_label(entry.device_index))
            .collect()
    }

    pub fn connections(&self) -> Vec<(u32, Option<ConnectionKind>)> {
        self.sorted_entries()
            .into_iter()
            .map(|entry| (entry.device_index, entry.kind))
            .collect()
    }

    fn sorted_entries(&self) -> Vec<&RosterEntry> {
        let mut entries: Vec<&RosterEntry> = self.peers.values().collect();
        entries.sort_by_key(|entry| entry.device_index);
        entries
    }
}

impl<K: Hash + Eq> Default for PeerRoster<K> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_connects_and_disconnects() {
        let mut roster = PeerRoster::new();
        assert!(roster.labels().is_empty());
        roster.connected("b", 2);
        roster.connected("a", 1);
        assert_eq!(roster.labels(), vec!["Device 1", "Device 2"]);
        assert!(roster.disconnected(&"b"));
        assert!(!roster.disconnected(&"b"));
        assert_eq!(roster.labels(), vec!["Device 1"]);
    }

    #[test]
    fn reconnect_of_the_same_peer_does_not_duplicate_it() {
        let mut roster = PeerRoster::new();
        roster.connected("a", 1);
        roster.connected("a", 1);
        assert_eq!(roster.labels().len(), 1);
    }

    #[test]
    fn connection_kind_is_reported_per_peer_and_only_when_it_changes() {
        let mut roster = PeerRoster::new();
        roster.connected("a", 1);
        roster.connected("b", 2);
        assert_eq!(roster.connections(), vec![(1, None), (2, None)]);
        assert!(roster.path_changed(&"b", ConnectionKind::Relayed));
        assert!(!roster.path_changed(&"b", ConnectionKind::Relayed));
        assert!(roster.path_changed(&"b", ConnectionKind::Direct));
        assert!(!roster.path_changed(&"missing", ConnectionKind::Direct));
        assert_eq!(
            roster.connections(),
            vec![(1, None), (2, Some(ConnectionKind::Direct))]
        );
    }

    #[test]
    fn reconnecting_forgets_the_previous_path() {
        let mut roster = PeerRoster::new();
        roster.connected("a", 1);
        roster.path_changed(&"a", ConnectionKind::Relayed);
        roster.connected("a", 1);
        assert_eq!(roster.connections(), vec![(1, None)]);
    }

    #[test]
    fn clear_reports_whether_anyone_was_connected() {
        let mut roster = PeerRoster::new();
        assert!(!roster.clear());
        roster.connected("a", 1);
        assert!(roster.clear());
        assert!(roster.labels().is_empty());
    }
}
