use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use tokio::sync::watch;

use super::kind::NetworkKind;
use super::transfer::{Slot, Transfer, TransferKind};

#[derive(Debug, Clone, Copy)]
struct Inputs {
    only_on_wifi: bool,
    network: NetworkKind,
}

impl Inputs {
    fn allows_heavy_transfer(self) -> bool {
        !(self.only_on_wifi && self.network.blocks_only_on_wifi())
    }
}

struct Core {
    inputs: Inputs,
    slots: HashMap<TransferKind, Arc<Slot>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkState {
    pub only_on_wifi: bool,
    pub supported: bool,
    pub network: NetworkKind,
    pub waiting: Vec<TransferKind>,
}

pub struct NetworkPolicy {
    core: Mutex<Core>,
    allowed: watch::Sender<bool>,
    state: watch::Sender<NetworkState>,
    supported: bool,
}

impl NetworkPolicy {
    pub fn new(only_on_wifi: bool, supported: bool) -> Self {
        let inputs = Inputs {
            only_on_wifi,
            network: NetworkKind::Unknown,
        };
        let allowed = !supported || inputs.allows_heavy_transfer();
        Self {
            allowed: watch::Sender::new(allowed),
            state: watch::Sender::new(NetworkState {
                only_on_wifi,
                supported,
                network: inputs.network,
                waiting: Vec::new(),
            }),
            core: Mutex::new(Core {
                inputs,
                slots: HashMap::new(),
            }),
            supported,
        }
    }

    pub fn network(&self) -> NetworkKind {
        self.lock().inputs.network
    }

    pub fn allowed_now(&self) -> bool {
        *self.allowed.borrow()
    }

    pub fn state(&self) -> NetworkState {
        self.state.borrow().clone()
    }

    pub fn subscribe_allowed(&self) -> watch::Receiver<bool> {
        self.allowed.subscribe()
    }

    pub fn subscribe_state(&self) -> watch::Receiver<NetworkState> {
        self.state.subscribe()
    }

    pub fn set_only_on_wifi(&self, only_on_wifi: bool) {
        self.update(|inputs| inputs.only_on_wifi = only_on_wifi);
    }

    pub fn set_network(&self, network: NetworkKind) {
        self.update(|inputs| inputs.network = network);
    }

    pub fn begin(self: &Arc<Self>, kind: TransferKind) -> Transfer {
        let slot = Arc::new(Slot::new());
        self.lock().slots.insert(kind, slot.clone());
        Transfer::new(self.clone(), kind, slot)
    }

    pub fn allow_mobile_data_once(&self, kind: TransferKind) -> bool {
        match self.lock().slots.get(&kind) {
            Some(slot) if slot.is_waiting() => {
                slot.grant();
                true
            }
            _ => false,
        }
    }

    pub(super) fn end(&self, kind: TransferKind, slot: &Arc<Slot>) {
        let mut core = self.lock();
        if core
            .slots
            .get(&kind)
            .is_some_and(|current| Arc::ptr_eq(current, slot))
        {
            core.slots.remove(&kind);
        }
        self.publish(&core);
    }

    pub(super) fn waiting_changed(&self) {
        let core = self.lock();
        self.publish(&core);
    }

    fn update(&self, change: impl FnOnce(&mut Inputs)) {
        let mut core = self.lock();
        change(&mut core.inputs);
        self.publish(&core);
    }

    fn publish(&self, core: &Core) {
        let inputs = core.inputs;
        let allowed = !self.supported || inputs.allows_heavy_transfer();
        self.allowed
            .send_if_modified(|current| std::mem::replace(current, allowed) != allowed);
        let mut waiting: Vec<TransferKind> = core
            .slots
            .iter()
            .filter(|(_, slot)| slot.is_waiting())
            .map(|(kind, _)| *kind)
            .collect();
        waiting.sort();
        let next = NetworkState {
            only_on_wifi: inputs.only_on_wifi,
            supported: self.supported,
            network: inputs.network,
            waiting,
        };
        self.state.send_if_modified(|current| {
            let changed = *current != next;
            *current = next;
            changed
        });
    }

    fn lock(&self) -> MutexGuard<'_, Core> {
        self.core.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_the_setting_off_every_network_is_allowed() {
        let policy = NetworkPolicy::new(false, true);
        for network in [
            NetworkKind::Cellular,
            NetworkKind::Offline,
            NetworkKind::Wifi,
        ] {
            policy.set_network(network);
            assert!(*policy.subscribe_allowed().borrow());
        }
    }

    #[test]
    fn with_the_setting_on_cellular_pauses_and_wifi_resumes() {
        let policy = NetworkPolicy::new(true, true);
        let allowed = policy.subscribe_allowed();
        policy.set_network(NetworkKind::Wifi);
        assert!(*allowed.borrow());
        policy.set_network(NetworkKind::Cellular);
        assert!(!*allowed.borrow());
        policy.set_network(NetworkKind::Ethernet);
        assert!(*allowed.borrow());
    }

    #[test]
    fn turning_the_setting_on_while_on_cellular_pauses_at_once() {
        let policy = NetworkPolicy::new(false, true);
        policy.set_network(NetworkKind::Cellular);
        let allowed = policy.subscribe_allowed();
        assert!(*allowed.borrow());
        policy.set_only_on_wifi(true);
        assert!(!*allowed.borrow());
        policy.set_only_on_wifi(false);
        assert!(*allowed.borrow());
    }

    #[test]
    fn a_network_that_has_not_been_read_yet_does_not_pause() {
        let policy = NetworkPolicy::new(true, true);
        assert_eq!(policy.network(), NetworkKind::Unknown);
        assert!(*policy.subscribe_allowed().borrow());
    }

    #[test]
    fn where_the_network_cannot_be_read_the_setting_never_pauses() {
        let policy = NetworkPolicy::new(true, false);
        policy.set_network(NetworkKind::Cellular);
        assert!(*policy.subscribe_allowed().borrow());
    }

    #[test]
    fn subscribers_wake_only_when_the_decision_changes() {
        let policy = NetworkPolicy::new(true, true);
        let mut allowed = policy.subscribe_allowed();
        allowed.mark_unchanged();
        policy.set_network(NetworkKind::Wifi);
        policy.set_network(NetworkKind::Ethernet);
        assert!(!allowed.has_changed().unwrap());
        policy.set_network(NetworkKind::Cellular);
        assert!(allowed.has_changed().unwrap());
    }

    #[test]
    fn ethernet_is_allowed_with_the_setting_on() {
        let policy = NetworkPolicy::new(true, true);
        policy.set_network(NetworkKind::Ethernet);
        assert!(policy.allowed_now());
        assert_eq!(policy.state().network, NetworkKind::Ethernet);
    }

    #[test]
    fn the_state_reports_the_setting_the_network_and_support() {
        let policy = NetworkPolicy::new(true, true);
        policy.set_network(NetworkKind::Cellular);
        assert_eq!(
            policy.state(),
            NetworkState {
                only_on_wifi: true,
                supported: true,
                network: NetworkKind::Cellular,
                waiting: Vec::new(),
            }
        );
    }
}
