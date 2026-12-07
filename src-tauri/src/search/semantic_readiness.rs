use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelFingerprint(Option<(u64, SystemTime)>);

impl ModelFingerprint {
    pub fn of_file(path: &Path) -> Self {
        let stamp = std::fs::metadata(path)
            .ok()
            .filter(|meta| meta.is_file())
            .and_then(|meta| Some((meta.len(), meta.modified().ok()?)));
        Self(stamp)
    }

    pub fn missing() -> Self {
        Self(None)
    }

    fn is_missing(self) -> bool {
        self.0.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Use,
    Skip,
    Pending,
    Warm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Loading,
    Ready,
    Unavailable,
}

struct State {
    fingerprint: Option<ModelFingerprint>,
    phase: Phase,
}

pub struct SemanticReadiness {
    state: Mutex<State>,
}

impl SemanticReadiness {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                fingerprint: None,
                phase: Phase::Idle,
            }),
        }
    }

    pub fn verdict(&self, fingerprint: ModelFingerprint) -> Verdict {
        let Ok(mut state) = self.state.lock() else {
            return Verdict::Skip;
        };
        if state.fingerprint != Some(fingerprint) {
            state.fingerprint = Some(fingerprint);
            state.phase = if fingerprint.is_missing() {
                Phase::Unavailable
            } else {
                Phase::Idle
            };
        }
        match state.phase {
            Phase::Ready => Verdict::Use,
            Phase::Loading => Verdict::Pending,
            Phase::Unavailable => Verdict::Skip,
            Phase::Idle => {
                state.phase = Phase::Loading;
                Verdict::Warm
            }
        }
    }

    /// Whether the model is loaded, without starting to load it.
    pub fn is_ready(&self, fingerprint: ModelFingerprint) -> bool {
        self.state.lock().is_ok_and(|state| {
            state.fingerprint == Some(fingerprint) && state.phase == Phase::Ready
        })
    }

    pub fn finish_loading(&self, fingerprint: ModelFingerprint, loaded: bool) -> bool {
        self.settle(fingerprint, Phase::Loading, loaded)
    }

    pub fn fail(&self, fingerprint: ModelFingerprint) {
        self.settle(fingerprint, Phase::Ready, false);
    }

    fn settle(&self, fingerprint: ModelFingerprint, from: Phase, ok: bool) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        if state.fingerprint != Some(fingerprint) || state.phase != from {
            return false;
        }
        state.phase = if ok { Phase::Ready } else { Phase::Unavailable };
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn present(len: u64) -> ModelFingerprint {
        ModelFingerprint(Some((len, SystemTime::UNIX_EPOCH)))
    }

    fn missing() -> ModelFingerprint {
        ModelFingerprint(None)
    }

    #[test]
    fn missing_model_is_skipped_on_every_keystroke() {
        let readiness = SemanticReadiness::new();
        for _ in 0..5 {
            assert_eq!(readiness.verdict(missing()), Verdict::Skip);
        }
    }

    #[test]
    fn present_model_is_warmed_once_then_used() {
        let readiness = SemanticReadiness::new();
        assert_eq!(readiness.verdict(present(1)), Verdict::Warm);
        assert_eq!(readiness.verdict(present(1)), Verdict::Pending);
        assert!(readiness.finish_loading(present(1), true));
        assert_eq!(readiness.verdict(present(1)), Verdict::Use);
    }

    #[test]
    fn asking_whether_the_model_is_ready_never_starts_loading_it() {
        let readiness = SemanticReadiness::new();
        assert!(!readiness.is_ready(present(1)));
        assert_eq!(readiness.verdict(present(1)), Verdict::Warm);
        assert!(!readiness.is_ready(present(1)));
        assert!(readiness.finish_loading(present(1), true));
        assert!(readiness.is_ready(present(1)));
        assert!(!readiness.is_ready(present(2)));
    }

    #[test]
    fn concurrent_cold_queries_share_one_load_and_remain_pending_until_it_settles() {
        let readiness = std::sync::Arc::new(SemanticReadiness::new());
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let queries: Vec<_> = (0..8)
            .map(|_| {
                let readiness = readiness.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    readiness.verdict(present(1))
                })
            })
            .collect();
        let verdicts: Vec<_> = queries
            .into_iter()
            .map(|query| query.join().unwrap())
            .collect();
        assert_eq!(verdicts.iter().filter(|v| **v == Verdict::Warm).count(), 1);
        assert_eq!(
            verdicts.iter().filter(|v| **v == Verdict::Pending).count(),
            7
        );
        assert!(readiness.finish_loading(present(1), true));
        assert_eq!(readiness.verdict(present(1)), Verdict::Use);
    }

    #[test]
    fn failed_load_is_not_retried_until_the_file_changes() {
        let readiness = SemanticReadiness::new();
        assert_eq!(readiness.verdict(present(1)), Verdict::Warm);
        assert!(!readiness.finish_loading(present(1), false));
        for _ in 0..3 {
            assert_eq!(readiness.verdict(present(1)), Verdict::Skip);
        }
        assert_eq!(readiness.verdict(present(2)), Verdict::Warm);
    }

    #[test]
    fn model_arriving_after_absence_is_picked_up() {
        let readiness = SemanticReadiness::new();
        assert_eq!(readiness.verdict(missing()), Verdict::Skip);
        assert_eq!(readiness.verdict(present(7)), Verdict::Warm);
    }

    #[test]
    fn a_load_for_a_replaced_file_is_ignored() {
        let readiness = SemanticReadiness::new();
        assert_eq!(readiness.verdict(present(1)), Verdict::Warm);
        assert_eq!(readiness.verdict(present(2)), Verdict::Warm);
        assert!(!readiness.finish_loading(present(1), true));
        assert_eq!(readiness.verdict(present(2)), Verdict::Pending);
        assert!(readiness.finish_loading(present(2), true));
        assert_eq!(readiness.verdict(present(2)), Verdict::Use);
    }

    #[test]
    fn encode_failure_retires_a_ready_model() {
        let readiness = SemanticReadiness::new();
        readiness.verdict(present(1));
        readiness.finish_loading(present(1), true);
        readiness.fail(present(1));
        assert_eq!(readiness.verdict(present(1)), Verdict::Skip);
    }

    #[test]
    fn fingerprint_of_a_missing_file_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text_model_int8.onnx");
        assert!(ModelFingerprint::of_file(&path).is_missing());
        std::fs::write(&path, b"x").unwrap();
        assert!(!ModelFingerprint::of_file(&path).is_missing());
    }
}
