use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use super::policy::NetworkPolicy;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransferKind {
    ModelDownload,
    UpdateDownload,
}

pub(super) struct Slot {
    mobile_data: watch::Sender<bool>,
    waiting: AtomicBool,
}

impl Slot {
    pub(super) fn new() -> Self {
        Self {
            mobile_data: watch::Sender::new(false),
            waiting: AtomicBool::new(false),
        }
    }

    pub(super) fn is_waiting(&self) -> bool {
        self.waiting.load(Ordering::SeqCst)
    }

    pub(super) fn grant(&self) {
        self.mobile_data.send_replace(true);
    }
}

pub struct Transfer {
    policy: Arc<NetworkPolicy>,
    kind: TransferKind,
    slot: Arc<Slot>,
}

impl Transfer {
    pub(super) fn new(policy: Arc<NetworkPolicy>, kind: TransferKind, slot: Arc<Slot>) -> Self {
        Self { policy, kind, slot }
    }

    pub async fn until_allowed(&self) {
        let mut allowed = self.policy.subscribe_allowed();
        let mut mobile_data = self.slot.mobile_data.subscribe();
        loop {
            if *allowed.borrow_and_update() || *mobile_data.borrow_and_update() {
                self.set_waiting(false);
                return;
            }
            self.set_waiting(true);
            tokio::select! {
                _ = allowed.changed() => {}
                _ = mobile_data.changed() => {}
            }
        }
    }

    pub async fn until_blocked(&self) {
        let mut allowed = self.policy.subscribe_allowed();
        let mut mobile_data = self.slot.mobile_data.subscribe();
        loop {
            if !*allowed.borrow_and_update() && !*mobile_data.borrow_and_update() {
                return;
            }
            tokio::select! {
                _ = allowed.changed() => {}
                _ = mobile_data.changed() => {}
            }
        }
    }

    fn set_waiting(&self, waiting: bool) {
        if self.slot.waiting.swap(waiting, Ordering::SeqCst) != waiting {
            self.policy.waiting_changed();
        }
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        self.slot.waiting.store(false, Ordering::SeqCst);
        self.policy.end(self.kind, &self.slot);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::network::kind::NetworkKind;

    async fn within<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::time::timeout(Duration::from_secs(2), future)
            .await
            .expect("the transfer did not settle")
    }

    async fn is_pending(future: impl std::future::Future<Output = ()>) -> bool {
        tokio::time::timeout(Duration::from_millis(100), future)
            .await
            .is_err()
    }

    fn on_cellular(only_on_wifi: bool) -> Arc<NetworkPolicy> {
        let policy = Arc::new(NetworkPolicy::new(only_on_wifi, true));
        policy.set_network(NetworkKind::Cellular);
        policy
    }

    #[tokio::test]
    async fn an_update_download_waits_on_mobile_data_and_the_button_lets_only_that_one_go() {
        let policy = on_cellular(true);
        let first = policy.begin(TransferKind::UpdateDownload);
        assert!(is_pending(first.until_allowed()).await);
        assert_eq!(policy.state().waiting, vec![TransferKind::UpdateDownload]);

        assert!(policy.allow_mobile_data_once(TransferKind::UpdateDownload));
        within(first.until_allowed()).await;
        assert!(policy.state().waiting.is_empty());
        assert!(policy.state().only_on_wifi);
        drop(first);

        let second = policy.begin(TransferKind::UpdateDownload);
        assert!(is_pending(second.until_allowed()).await);
        assert!(!policy.allow_mobile_data_once(TransferKind::ModelDownload));
    }

    #[tokio::test]
    async fn a_waiting_update_download_resumes_when_wifi_returns() {
        let policy = on_cellular(true);
        let transfer = policy.begin(TransferKind::UpdateDownload);
        let waiting = tokio::spawn({
            let policy = policy.clone();
            async move {
                let transfer = transfer;
                transfer.until_allowed().await;
                policy.state().waiting
            }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        policy.set_network(NetworkKind::Wifi);
        assert!(within(waiting).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_button_does_nothing_for_a_transfer_that_is_not_waiting() {
        let policy = on_cellular(false);
        let transfer = policy.begin(TransferKind::ModelDownload);
        within(transfer.until_allowed()).await;
        assert!(!policy.allow_mobile_data_once(TransferKind::ModelDownload));
        policy.set_only_on_wifi(true);
        assert!(is_pending(transfer.until_allowed()).await);
    }

    #[tokio::test]
    async fn a_running_transfer_is_told_to_stop_when_the_network_turns_mobile() {
        let policy = Arc::new(NetworkPolicy::new(true, true));
        policy.set_network(NetworkKind::Wifi);
        let transfer = policy.begin(TransferKind::ModelDownload);
        assert!(is_pending(transfer.until_blocked()).await);
        policy.set_network(NetworkKind::Cellular);
        within(transfer.until_blocked()).await;
        assert!(is_pending(transfer.until_allowed()).await);
        assert!(policy.allow_mobile_data_once(TransferKind::ModelDownload));
        assert!(is_pending(transfer.until_blocked()).await);
    }

    #[tokio::test]
    async fn dropping_a_transfer_clears_its_waiting_entry() {
        let policy = on_cellular(true);
        let transfer = policy.begin(TransferKind::ModelDownload);
        assert!(is_pending(transfer.until_allowed()).await);
        assert_eq!(policy.state().waiting, vec![TransferKind::ModelDownload]);
        drop(transfer);
        assert!(policy.state().waiting.is_empty());
    }
}
