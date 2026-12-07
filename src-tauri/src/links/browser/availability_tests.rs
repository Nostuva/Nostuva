use std::time::Duration;

use super::*;

#[test]
fn a_quick_background_and_foreground_is_sticky_for_every_subscriber() {
    let source = AppAvailabilitySource::new();
    source.foreground_observed();
    let first = source.subscribe();
    let second = source.subscribe();

    source.background_observed();
    source.foreground_observed();

    for subscription in [first, second] {
        let current = *subscription.receiver.borrow();
        assert_eq!(current.state, AvailabilityState::Foreground);
        assert_ne!(
            current.background_generation,
            subscription.background_generation
        );
        assert!(subscription.receiver.has_changed().unwrap());
    }
}

#[test]
fn repeated_unresolved_keeps_the_deadline_and_rejects_an_older_answer() {
    let source = AppAvailabilitySource::new();
    source.foreground_observed();
    let first = source.availability_unresolved();
    let deadline = source.current.borrow().unresolved.unwrap();
    let second = source.availability_unresolved();

    assert_ne!(first, second);
    assert_eq!(source.current.borrow().unresolved, Some(deadline));
    assert!(!source.resolve(first, true));
    assert_eq!(source.current.borrow().state, AvailabilityState::Unresolved);
    assert!(source.resolve(second, true));
    assert_eq!(source.current.borrow().state, AvailabilityState::Foreground);
}

#[test]
fn an_expired_answer_cannot_bypass_the_background_generation_before_timer_delivery() {
    let source = AppAvailabilitySource::new();
    source.foreground_observed();
    let subscription = source.subscribe();
    let epoch = source.availability_unresolved();
    source.current.send_modify(|snapshot| {
        snapshot.unresolved = Some(SessionDeadline::new(Duration::ZERO));
    });

    assert!(!source.resolve(epoch, true));
    assert_eq!(source.current.borrow().state, AvailabilityState::Background);
    source.foreground_observed();
    assert_ne!(
        source.current.borrow().background_generation,
        subscription.background_generation
    );
}

#[test]
fn generation_exhaustion_is_sticky_and_never_accepts_another_foreground() {
    let source = AppAvailabilitySource::new();
    source
        .current
        .send_modify(|snapshot| snapshot.epoch = u64::MAX);
    source.foreground_observed();
    assert!(source.current.borrow().exhausted);
    source.background_observed();
    source.foreground_observed();
    assert_eq!(source.current.borrow().state, AvailabilityState::Background);
    assert!(source.current.borrow().exhausted);
}

#[test]
fn process_uncertainty_closes_bound_admission_synchronously_before_return_can_win() {
    let source = AppAvailabilitySource::new();
    source.foreground_observed();
    let admission = Arc::new(CaptureAdmission::default());
    admission.reopen(admission.generation()).unwrap();
    let subscription = source.subscribe();
    subscription.bind_admission(&admission).unwrap();
    let pair = admission.begin_pair().unwrap();
    source.availability_unresolved();
    assert!(pair.cancellation().is_cancelled());
    assert_eq!(pair.mark_returned(), Err(BrowserError::Stale));
    source.foreground_observed();
    assert_eq!(pair.check(), Err(BrowserError::Stale));
}

#[test]
fn a_returned_pair_survives_process_uncertainty_but_not_hard_background() {
    let source = AppAvailabilitySource::new();
    source.foreground_observed();
    let admission = Arc::new(CaptureAdmission::default());
    admission.reopen(admission.generation()).unwrap();
    let subscription = source.subscribe();
    subscription.bind_admission(&admission).unwrap();
    let pair = admission.begin_pair().unwrap();
    pair.mark_returned().unwrap();
    let epoch = source.availability_unresolved();
    assert!(!pair.cancellation().is_cancelled());
    pair.check().unwrap();
    assert!(source.resolve(epoch, true));
    pair.check().unwrap();
    source.background_observed();
    source.foreground_observed();
    assert!(pair.cancellation().is_cancelled());
    assert_eq!(pair.check(), Err(BrowserError::Stale));
}

#[test]
fn a_new_unresolved_observation_is_inside_its_resolution_window() {
    let source = AppAvailabilitySource::new();
    source.foreground_observed();
    source.availability_unresolved();
    let snapshot = *source.current.borrow();
    assert!(!snapshot
        .unresolved
        .unwrap()
        .expired_when(snapshot.observed_at));
}
