use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Notify;

#[derive(Default)]
struct WorkState {
    closed: bool,
    active: usize,
}

#[derive(Clone, Default)]
pub(crate) struct WorkGroup {
    state: Arc<Mutex<WorkState>>,
    wake: Arc<Notify>,
}

impl WorkGroup {
    pub fn check(&self) -> Result<(), String> {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.closed {
            Err("Page session closed".into())
        } else {
            Ok(())
        }
    }

    pub fn enter(&self) -> Result<WorkGuard, String> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.closed {
            return Err("Page session closed".into());
        }
        state.active += 1;
        Ok(WorkGuard(self.clone()))
    }

    pub fn close(&self) {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .closed = true;
        self.wake.notify_one();
    }

    pub async fn finish(&self) -> Result<(), String> {
        self.close();
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let notified = self.wake.notified();
                if self
                    .state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .active
                    == 0
                {
                    break;
                }
                notified.await;
            }
        })
        .await
        .map_err(|_| "Page cleanup could not be confirmed".to_string())
    }
}

pub(crate) struct WorkGuard(WorkGroup);

impl Drop for WorkGuard {
    fn drop(&mut self) {
        self.0
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .active -= 1;
        self.0.wake.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;

    #[tokio::test]
    async fn finish_closes_admission_and_joins_effectful_work() {
        let group = WorkGroup::default();
        let parser = group.enter().unwrap();
        let finish = group.finish();
        tokio::pin!(finish);
        assert!(
            std::future::poll_fn(|cx| std::task::Poll::Ready(
                finish.as_mut().poll(cx).is_pending()
            ))
            .await
        );
        assert!(group.enter().is_err());
        drop(parser);
        finish.await.unwrap();
        assert!(group.check().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn an_unjoined_parser_is_unconfirmed_at_the_cleanup_deadline() {
        let group = WorkGroup::default();
        let parser = group.enter().unwrap();
        assert!(group.finish().await.is_err());
        drop(parser);
        group.finish().await.unwrap();
    }
}
