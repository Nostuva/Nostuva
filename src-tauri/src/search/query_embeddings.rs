//! The search field's query embeddings: a small recently-used cache, and one
//! lane so a query typed later never queues behind an earlier one.

use crate::search::semantic_readiness::ModelFingerprint;
use once_cell::sync::Lazy;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const CAPACITY: usize = 64;

type Key = (ModelFingerprint, String);

pub struct QueryEmbeddings {
    recent: Mutex<Vec<(Key, Vec<f32>)>>,
    latest: AtomicU64,
    prepared: AtomicU64,
    lane: tokio::sync::Mutex<()>,
}

static SHELL: Lazy<QueryEmbeddings> = Lazy::new(QueryEmbeddings::new);

pub fn shell() -> &'static QueryEmbeddings {
    &SHELL
}

pub struct Ticket(u64);

/// Words embedded ahead of their search while the field waits out its
/// debounce. A preparation never supersedes a search; a later preparation or
/// search supersedes it.
pub struct Preparation {
    prepared: u64,
    searched: u64,
}

impl QueryEmbeddings {
    pub fn new() -> Self {
        Self {
            recent: Mutex::new(Vec::new()),
            latest: AtomicU64::new(0),
            prepared: AtomicU64::new(0),
            lane: tokio::sync::Mutex::new(()),
        }
    }

    pub fn cached(&self, fingerprint: ModelFingerprint, words: &str) -> Option<Vec<f32>> {
        let mut recent = self.recent.lock().ok()?;
        let position = recent
            .iter()
            .position(|((print, text), _)| *print == fingerprint && text == words)?;
        let entry = recent.remove(position);
        let embedding = entry.1.clone();
        recent.push(entry);
        Some(embedding)
    }

    pub fn remember(&self, fingerprint: ModelFingerprint, words: &str, embedding: &[f32]) {
        let Ok(mut recent) = self.recent.lock() else {
            return;
        };
        recent.retain(|((print, text), _)| !(*print == fingerprint && text == words));
        if recent.len() >= CAPACITY {
            recent.remove(0);
        }
        recent.push(((fingerprint, words.to_string()), embedding.to_vec()));
    }

    /// Marks a new query as the latest; any earlier query still waiting for
    /// the lane is then superseded.
    pub fn ticket(&self) -> Ticket {
        Ticket(self.latest.fetch_add(1, Ordering::SeqCst) + 1)
    }

    pub fn is_latest(&self, ticket: &Ticket) -> bool {
        self.latest.load(Ordering::SeqCst) == ticket.0
    }

    pub fn preparation(&self) -> Preparation {
        Preparation {
            prepared: self.prepared.fetch_add(1, Ordering::SeqCst) + 1,
            searched: self.latest.load(Ordering::SeqCst),
        }
    }

    pub fn is_current(&self, preparation: &Preparation) -> bool {
        self.prepared.load(Ordering::SeqCst) == preparation.prepared
            && self.latest.load(Ordering::SeqCst) == preparation.searched
    }

    pub async fn lane(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.lane.lock().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_keeps_the_most_recently_used_words_per_model() {
        let cache = QueryEmbeddings::new();
        let model = ModelFingerprint::missing();
        for index in 0..CAPACITY {
            cache.remember(model, &format!("w{index}"), &[index as f32]);
        }
        assert_eq!(cache.cached(model, "w0"), Some(vec![0.0]));
        cache.remember(model, "fresh", &[1.5]);
        assert_eq!(cache.cached(model, "w0"), Some(vec![0.0]));
        assert_eq!(cache.cached(model, "w1"), None);
        assert_eq!(cache.cached(model, "fresh"), Some(vec![1.5]));
    }

    #[test]
    fn a_preparation_never_supersedes_a_search_but_yields_to_later_work() {
        let cache = QueryEmbeddings::new();
        let search = cache.ticket();
        let first = cache.preparation();
        assert!(cache.is_latest(&search));
        assert!(cache.is_current(&first));
        let second = cache.preparation();
        assert!(!cache.is_current(&first));
        assert!(cache.is_current(&second));
        let later_search = cache.ticket();
        assert!(!cache.is_current(&second));
        assert!(cache.is_latest(&later_search));
    }

    #[test]
    fn a_later_ticket_supersedes_an_earlier_one() {
        let cache = QueryEmbeddings::new();
        let first = cache.ticket();
        assert!(cache.is_latest(&first));
        let second = cache.ticket();
        assert!(!cache.is_latest(&first));
        assert!(cache.is_latest(&second));
    }
}
