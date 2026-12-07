use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::sync::{oneshot, watch, OwnedSemaphorePermit, Semaphore};

use crate::address::AddressError;

const MAX_LOOKUPS: usize = 4;
const MAX_ANSWERS: usize = 64;

/// Fixed answers for hostnames in tests, so DNS rebinding is tested without a network.
#[cfg(test)]
static TEST_ANSWERS: std::sync::Mutex<Vec<(&str, IpAddr)>> = std::sync::Mutex::new(Vec::new());

/// Answers `host` with `address` until dropped.
#[cfg(test)]
pub(crate) struct TestAnswer(&'static str);

#[cfg(test)]
impl TestAnswer {
    pub(crate) fn set(host: &'static str, address: IpAddr) -> Self {
        TEST_ANSWERS.lock().unwrap().push((host, address));
        Self(host)
    }
}

#[cfg(test)]
impl Drop for TestAnswer {
    fn drop(&mut self) {
        if let Ok(mut answers) = TEST_ANSWERS.lock() {
            answers.retain(|(host, _)| *host != self.0);
        }
    }
}

fn budget() -> &'static DnsBudget {
    static BUDGET: OnceLock<DnsBudget> = OnceLock::new();
    BUDGET.get_or_init(|| DnsBudget::new(MAX_LOOKUPS))
}

pub fn subscribe_dns_availability() -> watch::Receiver<u64> {
    budget().available.subscribe()
}

pub(crate) async fn lookup(host: &str, port: u16) -> Result<Vec<SocketAddr>, AddressError> {
    if let Ok(address) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(address, port)]);
    }
    #[cfg(test)]
    if let Some(&(_, address)) = TEST_ANSWERS
        .lock()
        .unwrap()
        .iter()
        .find(|(name, _)| *name == host)
    {
        return Ok(vec![SocketAddr::new(address, port)]);
    }
    let host = host.to_owned();
    budget()
        .resolve(move || {
            (host.as_str(), port)
                .to_socket_addrs()
                .map(|items| items.take(MAX_ANSWERS + 1).collect())
        })
        .await
}

struct DnsBudget {
    permits: Arc<Semaphore>,
    available: watch::Sender<u64>,
}

struct LookupPermit {
    permit: Option<OwnedSemaphorePermit>,
    available: watch::Sender<u64>,
}

impl Drop for LookupPermit {
    fn drop(&mut self) {
        drop(self.permit.take());
        self.available
            .send_modify(|generation| *generation = generation.wrapping_add(1));
    }
}

impl DnsBudget {
    fn new(limit: usize) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(limit)),
            available: watch::Sender::new(0),
        }
    }

    async fn resolve<F>(&self, lookup: F) -> Result<Vec<SocketAddr>, AddressError>
    where
        F: FnOnce() -> std::io::Result<Vec<SocketAddr>> + Send + 'static,
    {
        let permit = self
            .permits
            .clone()
            .try_acquire_owned()
            .map_err(|_| AddressError::Busy)?;
        let permit = LookupPermit {
            permit: Some(permit),
            available: self.available.clone(),
        };
        let (send, receive) = oneshot::channel();
        tokio::task::spawn_blocking(move || {
            let result = lookup();
            drop(permit);
            let _ = send.send(result);
        });
        let result = tokio::time::timeout(Duration::from_secs(10), receive)
            .await
            .map_err(|_| AddressError::Lookup("Page DNS lookup timed out".into()))?
            .map_err(|_| AddressError::Lookup("Page DNS lookup failed".into()))?
            .map_err(|_| AddressError::Lookup("Page DNS lookup failed".into()))?;
        if result.is_empty() || result.len() > MAX_ANSWERS {
            return Err(AddressError::Private);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancelled_dns_is_inert_and_its_bounded_orphan_capacity_recovers() {
        let budget = Arc::new(DnsBudget::new(1));
        let mut available = budget.available.subscribe();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let destination = listener.local_addr().unwrap();
        let (started, ready) = oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let worker_budget = budget.clone();
        let task = tokio::spawn(async move {
            worker_budget
                .resolve(move || {
                    let _ = started.send(());
                    wait.recv().unwrap();
                    Ok(vec![destination])
                })
                .await
        });
        ready.await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert!(matches!(
            budget.resolve(|| Ok(Vec::new())).await,
            Err(AddressError::Busy)
        ));
        release.send(()).unwrap();
        available.changed().await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(20), listener.accept())
                .await
                .is_err()
        );
        let permit = budget.permits.clone().acquire_owned().await.unwrap();
        drop(permit);
        assert_eq!(
            budget
                .resolve(|| Ok(vec!["127.0.0.1:80".parse().unwrap()]))
                .await
                .unwrap()
                .len(),
            1
        );
    }
}
