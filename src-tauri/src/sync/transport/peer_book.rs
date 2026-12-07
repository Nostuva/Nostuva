use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Mutex;
use std::time::{Duration, Instant};

enum Entry<C> {
    Dialing,
    Connected { session: u64, handle: C },
}

struct BookState<K, C> {
    entries: HashMap<K, Entry<C>>,
    cooldowns: HashMap<K, Instant>,
    known: HashSet<K>,
    pinned: HashSet<K>,
}

pub struct PeerBook<K, C> {
    state: Mutex<BookState<K, C>>,
}

impl<K: Hash + Eq + Copy, C> PeerBook<K, C> {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(BookState {
                entries: HashMap::new(),
                cooldowns: HashMap::new(),
                known: HashSet::new(),
                pinned: HashSet::new(),
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BookState<K, C>> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn remember(&self, peer: K) {
        self.lock().known.insert(peer);
    }

    pub fn pin(&self, peer: K) {
        let mut state = self.lock();
        state.pinned.insert(peer);
        state.known.insert(peer);
    }

    pub fn unpin(&self, peer: &K) {
        let mut state = self.lock();
        state.pinned.remove(peer);
        state.known.remove(peer);
    }

    pub fn forget(&self, peer: &K) {
        let mut state = self.lock();
        if !state.pinned.contains(peer) {
            state.known.remove(peer);
        }
    }

    pub fn known_peers(&self) -> Vec<K> {
        self.lock().known.iter().copied().collect()
    }

    pub fn is_cooling_down(&self, peer: &K, now: Instant) -> bool {
        self.lock()
            .cooldowns
            .get(peer)
            .is_some_and(|until| *until > now)
    }

    pub fn begin_dial(&self, peer: K, now: Instant) -> bool {
        let mut state = self.lock();
        let cooling = state.cooldowns.get(&peer).is_some_and(|until| *until > now);
        if cooling || state.entries.contains_key(&peer) {
            return false;
        }
        state.entries.insert(peer, Entry::Dialing);
        true
    }

    pub fn dial_failed(&self, peer: K, now: Instant, cooldown: Duration) {
        let mut state = self.lock();
        if matches!(state.entries.get(&peer), Some(Entry::Dialing)) {
            state.entries.remove(&peer);
        }
        state.cooldowns.insert(peer, now + cooldown);
    }

    pub fn cool_down(&self, peer: K, now: Instant, cooldown: Duration) {
        self.lock().cooldowns.insert(peer, now + cooldown);
    }

    pub fn connected(&self, peer: K, session: u64, handle: C) -> Option<C> {
        let mut state = self.lock();
        state.cooldowns.remove(&peer);
        match state
            .entries
            .insert(peer, Entry::Connected { session, handle })
        {
            Some(Entry::Connected { handle, .. }) => Some(handle),
            _ => None,
        }
    }

    pub fn disconnected(&self, peer: &K, session: u64) -> bool {
        let mut state = self.lock();
        let is_current = matches!(
            state.entries.get(peer),
            Some(Entry::Connected { session: current, .. }) if *current == session
        );
        if is_current {
            state.entries.remove(peer);
        }
        is_current
    }

    #[cfg(test)]
    pub fn connected_peers(&self) -> Vec<K> {
        self.lock()
            .entries
            .iter()
            .filter(|(_, entry)| matches!(entry, Entry::Connected { .. }))
            .map(|(peer, _)| *peer)
            .collect()
    }

    pub fn drain_connections(&self) -> Vec<C> {
        let mut state = self.lock();
        let drained = std::mem::take(&mut state.entries);
        drained
            .into_values()
            .filter_map(|entry| match entry {
                Entry::Connected { handle, .. } => Some(handle),
                Entry::Dialing => None,
            })
            .collect()
    }
}

impl<K: Hash + Eq + Copy, C> Default for PeerBook<K, C> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn only_one_dial_per_peer_at_a_time() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        let now = Instant::now();
        assert!(book.begin_dial(1, now));
        assert!(!book.begin_dial(1, now));
        assert!(book.begin_dial(2, now));
    }

    #[test]
    fn failed_dial_waits_out_its_cooldown() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        let now = Instant::now();
        assert!(book.begin_dial(1, now));
        book.dial_failed(1, now, 10 * SECOND);
        assert!(book.is_cooling_down(&1, now + 5 * SECOND));
        assert!(!book.begin_dial(1, now + 5 * SECOND));
        assert!(!book.is_cooling_down(&1, now + 11 * SECOND));
        assert!(book.begin_dial(1, now + 11 * SECOND));
    }

    #[test]
    fn connected_peer_is_not_dialed_again() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        let now = Instant::now();
        assert!(book.begin_dial(1, now));
        assert_eq!(book.connected(1, 1, "first"), None);
        assert!(!book.begin_dial(1, now));
        assert_eq!(book.connected_peers(), vec![1]);
    }

    #[test]
    fn newer_connection_replaces_the_older_one() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        assert_eq!(book.connected(1, 1, "old"), None);
        assert_eq!(book.connected(1, 2, "new"), Some("old"));
        assert!(!book.disconnected(&1, 1));
        assert_eq!(book.connected_peers(), vec![1]);
        assert!(book.disconnected(&1, 2));
        assert!(book.connected_peers().is_empty());
    }

    #[test]
    fn disconnect_makes_the_peer_dialable_again() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        let now = Instant::now();
        book.connected(1, 1, "conn");
        assert!(book.disconnected(&1, 1));
        assert!(book.begin_dial(1, now));
    }

    #[test]
    fn successful_connection_clears_a_cooldown() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        let now = Instant::now();
        book.cool_down(1, now, 60 * SECOND);
        book.connected(1, 1, "conn");
        assert!(!book.is_cooling_down(&1, now));
    }

    #[test]
    fn drain_returns_every_live_connection_and_empties_the_book() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        book.connected(1, 1, "a");
        book.connected(2, 2, "b");
        assert!(book.begin_dial(3, Instant::now()));
        let mut drained = book.drain_connections();
        drained.sort();
        assert_eq!(drained, vec!["a", "b"]);
        assert!(book.connected_peers().is_empty());
    }

    #[test]
    fn known_peers_are_remembered_and_forgotten() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        book.remember(1);
        book.remember(1);
        book.remember(2);
        book.forget(&2);
        assert_eq!(book.known_peers(), vec![1]);
    }

    #[test]
    fn pinned_peers_survive_discovery_expiry() {
        let book: PeerBook<u8, &str> = PeerBook::new();
        book.remember(1);
        book.pin(2);
        book.forget(&1);
        book.forget(&2);
        assert_eq!(book.known_peers(), vec![2]);
    }
}
