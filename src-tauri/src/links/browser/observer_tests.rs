use super::*;

fn key() -> BrowserSessionKey {
    BrowserSessionKey {
        session_id: uuid::Uuid::new_v4().to_string(),
    }
}
fn page(key: &BrowserSessionKey, generation: u32) -> BrowserPageState {
    BrowserPageState {
        key: key.clone(),
        viewed_url: "https://example.com/".into(),
        document_generation: generation,
        can_go_back: false,
        loading: false,
    }
}

#[test]
fn observations_before_begin_completes_never_open_capture_implicitly() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    observer.observe(BrowserAction::PageChanged(page(&key, 1)));
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: true,
    });
    assert_eq!(
        observer.availability().borrow().state,
        AvailabilityState::Foreground
    );
    assert!(matches!(
        observer.admission().begin_pair(),
        Err(BrowserError::Busy)
    ));
}

#[test]
fn unresolved_preserves_a_returned_pair_but_closes_new_admission_without_draining_actions() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    observer.observe(BrowserAction::PageChanged(page(&key, 1)));
    observer
        .admission()
        .reopen(observer.admission().generation())
        .unwrap();
    let pair = observer.admission().begin_pair().unwrap();
    pair.mark_returned().unwrap();
    observer.observe(BrowserAction::AvailabilityUnresolved { key });
    assert!(!pair.cancellation().is_cancelled());
    pair.check().unwrap();
    assert!(matches!(
        observer.admission().begin_pair(),
        Err(BrowserError::Busy)
    ));
    assert!(!observer.cancellation().is_cancelled());
}

#[test]
fn repeated_unresolved_never_extends_the_first_resolution_deadline() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    observer.observe(BrowserAction::AvailabilityUnresolved { key: key.clone() });
    let first = observer.availability().borrow().unresolved.unwrap();
    observer.observe(BrowserAction::AvailabilityUnresolved { key: key.clone() });
    assert_eq!(observer.availability().borrow().unresolved, Some(first));
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: true,
    });
    assert!(!observer.resolve_timeout(first));
    assert_eq!(
        observer.availability().borrow().state,
        AvailabilityState::Foreground
    );
}

#[test]
fn an_unresolved_protected_session_expires_independently_of_capture_requests() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), true);
    observer.observe(BrowserAction::AvailabilityUnresolved { key: key.clone() });
    let expired = SessionDeadline::new(Duration::ZERO);
    observer
        .availability
        .current
        .send_modify(|availability| availability.unresolved = Some(expired));
    assert!(observer.resolve_timeout(expired));
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: true,
    });
    assert!(observer.cancellation().is_cancelled());
    assert_eq!(
        observer.availability().borrow().state,
        AvailabilityState::Background
    );
    assert_eq!(observer.availability().borrow().background_generation, 1);
}

#[test]
fn page_updates_coalesce_without_overflow_and_stale_or_foreign_updates_cannot_replace_them() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    for generation in 1..100 {
        observer.observe(BrowserAction::PageChanged(page(&key, generation)));
    }
    observer.observe(BrowserAction::PageChanged(page(&key, 1)));
    observer.observe(BrowserAction::PageChanged(page(&self::key(), 200)));
    assert_eq!(
        observer
            .pages()
            .borrow()
            .as_ref()
            .unwrap()
            .document_generation,
        99
    );
    assert!(!observer.cancellation().is_cancelled());
}

#[test]
fn repeated_capture_and_enrollment_intents_coalesce_without_losing_close_or_failure() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    observer.observe(BrowserAction::AvailabilityChanged {
        key: key.clone(),
        foreground: true,
    });
    for _ in 0..1000 {
        observer.observe(BrowserAction::CaptureRequested(page(&key, 1)));
    }
    for enabled in [true, false, true, false] {
        observer.observe(BrowserAction::EnrollmentRequested {
            key: key.clone(),
            enabled,
        });
    }
    assert!(!observer.cancellation().is_cancelled());
    assert_eq!(
        observer.captures().borrow().as_ref().unwrap().sequence,
        1000
    );
    assert!(!observer.enrollments().borrow().as_ref().unwrap().enabled);
    observer.observe(BrowserAction::CloseRequested(key.clone()));
    assert!(observer.cancellation().is_cancelled());
    observer.observe(BrowserAction::Failed {
        key,
        error: BrowserError::CleanupFailed,
    });
    assert_eq!(
        *observer.failures().borrow(),
        Some(BrowserError::CleanupFailed)
    );
}

#[test]
fn capture_requested_while_backgrounded_is_not_replayed_on_foreground() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    observer.observe(BrowserAction::AvailabilityChanged {
        key: key.clone(),
        foreground: false,
    });
    observer.observe(BrowserAction::CaptureRequested(page(&key, 1)));
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: true,
    });
    assert!(observer.captures().borrow().is_none());
}

#[test]
fn transitional_non_web_documents_close_capture_admission_without_ending_preparation() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    observer
        .admission()
        .reopen(observer.admission().generation())
        .unwrap();
    let pair = observer.admission().begin_pair().unwrap();
    let mut blank = page(&key, 1);
    blank.viewed_url = "about:blank".into();
    observer.observe(BrowserAction::PageChanged(blank.clone()));
    observer.observe(BrowserAction::CaptureRequested(blank));
    assert!(pair.cancellation().is_cancelled());
    assert!(!observer.cancellation().is_cancelled());
    assert!(observer.captures().borrow().is_none());
    assert_eq!(
        observer.pages().borrow().as_ref().unwrap().viewed_url,
        "about:blank"
    );
}

#[test]
fn a_quick_background_foreground_cycle_remains_visible_to_the_actor() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    observer.observe(BrowserAction::AvailabilityChanged {
        key: key.clone(),
        foreground: false,
    });
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: true,
    });
    let current = *observer.availability().borrow();
    assert_eq!(current.state, AvailabilityState::Foreground);
    assert_eq!(current.background_generation, 1);
    assert!(!observer.cancellation().is_cancelled());
}

#[test]
fn protected_background_is_sticky_even_if_foreground_returns_before_the_actor_wakes() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), true);
    observer.observe(BrowserAction::AvailabilityChanged {
        key: key.clone(),
        foreground: false,
    });
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: true,
    });
    assert!(observer.cancellation().is_cancelled());
    assert_eq!(
        observer.availability().borrow().state,
        AvailabilityState::Background
    );
}

#[test]
fn a_protected_enrollment_request_cannot_create_a_grant() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), true);
    let receiver = observer.enrollments();
    observer.observe(BrowserAction::EnrollmentRequested { key, enabled: true });
    assert!(receiver.borrow().is_none());
    assert!(observer.cancellation().is_cancelled());
    assert_eq!(
        *observer.failures().borrow(),
        Some(BrowserError::Unsupported)
    );
}

#[test]
fn a_capture_intent_cannot_follow_a_new_document_or_a_new_admission_generation() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    observer.observe(BrowserAction::AvailabilityChanged {
        key: key.clone(),
        foreground: true,
    });
    observer.observe(BrowserAction::CaptureRequested(page(&key, 1)));
    let intent = observer.captures().borrow().clone().unwrap();
    assert!(intent.matches(&page(&key, 1), observer.admission().generation()));
    observer.observe(BrowserAction::PageChanged(page(&key, 2)));
    assert!(!intent.matches(&page(&key, 2), observer.admission().generation()));
    observer.observe(BrowserAction::CaptureRequested(page(&key, 1)));
    assert_eq!(
        observer.captures().borrow().as_ref().unwrap().sequence,
        intent.sequence
    );
    assert!(!intent.matches(&page(&key, 1), observer.admission().generation()));
}

#[test]
fn an_over_bound_native_capture_url_is_rejected_without_entering_page_or_intent_storage() {
    let key = key();
    let observer = SessionObserver::new(key.clone(), false);
    let mut oversized = page(&key, 1);
    oversized.viewed_url = "x".repeat(8193);
    observer.observe(BrowserAction::CaptureRequested(oversized));
    assert!(observer.cancellation().is_cancelled());
    assert!(observer.pages().borrow().is_none());
    assert!(observer.captures().borrow().is_none());
    assert_eq!(
        *observer.failures().borrow(),
        Some(BrowserError::NativeFailure)
    );
}
