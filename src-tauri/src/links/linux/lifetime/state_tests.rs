use super::*;

fn ready() -> Arc<NativeGate> {
    let gate = NativeGate::new(AppAvailabilitySource::new());
    assert!(gate.reading(
        gate.ticket(),
        Reading {
            active: true,
            locked: false,
        },
    ));
    gate.observe_focus(true);
    gate
}

fn unlocked() -> Reading {
    Reading {
        active: true,
        locked: false,
    }
}

#[test]
fn initial_unknown_cannot_publish_a_foreground_or_start_a_resolution() {
    let gate = NativeGate::new(AppAvailabilitySource::new());
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_none());
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn repeated_loss_keeps_the_first_epoch_and_resolution_clears_it() {
    let gate = ready();
    let first = gate.observe_focus(false).unwrap();
    assert!(gate.observe_focus(false).is_none());
    assert_eq!(gate.recheck(first, true), Some(true));
    let second = gate.observe_focus(false).unwrap();
    assert_ne!(first, second);
    assert_eq!(gate.recheck(first, true), None);
    assert_eq!(gate.recheck(second, false), Some(true));
    assert!(gate.observe_focus(false).is_none());
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn a_lock_rejects_an_older_query_and_requires_a_query_started_after_focus_regain() {
    let gate = ready();
    let before_lock = gate.ticket();
    let interval = gate.observe_focus(false).unwrap();
    gate.lock_requested();
    assert_eq!(gate.recheck(interval, true), None);
    assert!(!gate.reading(before_lock, unlocked()));
    let before_focus = gate.ticket();
    gate.focus_regained();
    assert!(gate.reading(before_focus, unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_none());
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn a_new_lock_fences_an_unlock_query_even_after_its_focus_event() {
    let gate = ready();
    gate.lock_requested();
    gate.focus_regained();
    let stale = gate.ticket();
    gate.lock_requested();
    assert!(!gate.reading(stale, unlocked()));
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_none());
    gate.focus_regained();
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn a_confirmed_hint_unlock_can_precede_the_session_becoming_active() {
    let gate = ready();
    gate.lock_requested();
    gate.changed_values(Some(false), Some(true));
    gate.changed_values(None, Some(false));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_none());
    gate.changed_values(Some(true), None);
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn authority_loss_requires_a_fresh_observation_instead_of_an_old_active_flag() {
    let gate = ready();
    let interval = gate.observe_focus(false).unwrap();
    gate.unavailable();
    assert_eq!(gate.recheck(interval, true), None);
    gate.binding_started();
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_none());
    gate.focus_regained();
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn resume_does_not_reuse_a_focus_event_observed_before_sleep_ended() {
    let gate = ready();
    gate.sleep(true);
    gate.focus_regained();
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.sleep(false);
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_none());
    gate.focus_regained();
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn invalidated_properties_discard_old_reads_but_allow_a_fresh_authoritative_snapshot() {
    let gate = ready();
    let stale = gate.ticket();
    gate.invalidated();
    assert!(!gate.reading(stale, unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_none());
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn a_stale_snapshot_cannot_turn_a_new_sleep_notification_into_resume() {
    let gate = ready();
    let stale = gate.ticket();
    gate.sleep(true);
    assert!(!gate.reading_with_sleep(stale, unlocked(), false));
    gate.focus_regained();
    assert!(gate.reading(gate.ticket(), unlocked()));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_none());
    gate.sleep(false);
    gate.focus_regained();
    assert!(gate.reading_with_sleep(gate.ticket(), unlocked(), false));
    gate.observe_focus(true);
    assert!(gate.observe_focus(false).is_some());
}

#[test]
fn expired_resolution_needs_real_focus_and_fresh_authority_before_any_resample_reopens() {
    for notify in [false, true] {
        let gate = ready();
        let epoch = gate.observe_focus(false).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(230));
        if notify {
            assert!(gate.observe_focus(true).is_none());
        } else {
            assert_eq!(gate.recheck(epoch, true), Some(false));
        }
        gate.observe_focus(true);
        assert!(gate.reading(gate.ticket(), unlocked()));
        gate.observe_focus(true);
        assert!(gate.observe_focus(false).is_none());
        gate.focus_regained();
        assert!(gate.reading(gate.ticket(), unlocked()));
        gate.observe_focus(true);
        assert!(gate.observe_focus(false).is_some());
    }
}
