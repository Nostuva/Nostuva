use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use super::fixture::*;
use crate::sync::devices;
use crate::sync::exchange::{PullObserver, PullProgress};
use crate::sync::protocol::DeviceProfile;

#[derive(Default)]
struct Recorder {
    seen: Mutex<Vec<PullProgress>>,
    roster_changes: AtomicU32,
}

impl PullObserver for Recorder {
    fn progress(&self, progress: PullProgress) {
        self.seen.lock().unwrap().push(progress);
    }

    fn roster_changed(&self) {
        self.roster_changes.fetch_add(1, Ordering::SeqCst);
    }
}

fn device_hex(byte: char) -> String {
    byte.to_string().repeat(64)
}

#[tokio::test]
async fn progress_reaches_the_total_only_through_acknowledged_batches() {
    let provider = Peer::new("device-a").await;
    let mut puller = Peer::new("device-b").await;
    provider.seed_library("alpha", 12).await;
    let recorder = Arc::new(Recorder::default());
    puller.ctx = puller.ctx.clone().with_observer(recorder.clone());

    let report = pull_between(&puller, &provider).await.unwrap();

    let seen = recorder.seen.lock().unwrap().clone();
    assert!(report.is_complete());
    assert!(seen.len() >= 2, "{seen:?}");
    assert!(seen.iter().all(|p| p.done <= p.total));
    assert!(seen.windows(2).all(|pair| pair[0].done <= pair[1].done));
    let first = seen.first().unwrap();
    assert!(first.total > 0 && first.done < first.total, "{first:?}");
    let last = seen.last().unwrap();
    assert_eq!(last.done, last.total);
    assert_eq!(last.total, report.requested_versions);
}

#[tokio::test]
async fn a_pull_with_nothing_to_fetch_reports_no_progress_items() {
    let a = Peer::new("device-a").await;
    let mut b = Peer::new("device-b").await;
    a.seed_library("alpha", 3).await;
    settle(&a, &b).await;
    let recorder = Arc::new(Recorder::default());
    b.ctx = b.ctx.clone().with_observer(recorder.clone());

    pull_between(&b, &a).await.unwrap();

    assert!(recorder.seen.lock().unwrap().iter().all(|p| p.total == 0));
}

#[tokio::test]
async fn the_hello_carries_the_device_name_into_the_pullers_device_list() {
    let mut provider = Peer::new(&device_hex('a')).await;
    let puller = Peer::new(&device_hex('b')).await;
    provider.ctx = provider.ctx.clone().with_profile(DeviceProfile {
        name: "Studio laptop".to_string(),
        platform: "linux".to_string(),
    });
    devices::note_authenticated_peer(puller.pool(), 41, &[0xaa; 32])
        .await
        .unwrap();

    pull_between(&puller, &provider).await.unwrap();

    let (name, platform): (String, String) = sqlx::query_as(
        "SELECT device_name, device_platform FROM account_devices WHERE device_index = 41",
    )
    .fetch_one(puller.pool())
    .await
    .unwrap();
    assert_eq!(
        (name.as_str(), platform.as_str()),
        ("Studio laptop", "linux")
    );
}

#[tokio::test]
async fn a_peer_name_that_arrives_after_the_connection_tells_the_observer_once() {
    let mut provider = Peer::new(&device_hex('a')).await;
    let mut puller = Peer::new(&device_hex('b')).await;
    provider.ctx = provider.ctx.clone().with_profile(DeviceProfile {
        name: "Laptop B".to_string(),
        platform: "linux".to_string(),
    });
    let recorder = Arc::new(Recorder::default());
    puller.ctx = puller.ctx.clone().with_observer(recorder.clone());
    devices::note_authenticated_peer(puller.pool(), 41, &[0xaa; 32])
        .await
        .unwrap();
    assert_eq!(recorder.roster_changes.load(Ordering::SeqCst), 0);

    pull_between(&puller, &provider).await.unwrap();
    assert_eq!(recorder.roster_changes.load(Ordering::SeqCst), 1);

    pull_between(&puller, &provider).await.unwrap();
    assert_eq!(recorder.roster_changes.load(Ordering::SeqCst), 1);
}
