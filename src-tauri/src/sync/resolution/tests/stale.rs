use super::fixture::*;
use crate::sync::exchange::tests::fixture::pull_between;
use crate::sync::resolution::{resolve_plain, Choice, Outcome, Pick};
use crate::sync::versions::load_payload;

#[tokio::test]
async fn an_unsaved_local_edit_makes_the_choice_stale_and_loses_no_branch() {
    let (a, b) = pair_with_both_edits().await;
    let shown = only_conflict(&b).await;
    b.set_body("shared", "typed while the conflict screen was open")
        .await;

    let outcome = choose(&b, &shown, Choice::Theirs).await;

    let refresh = outcome.refresh().expect("the choice was stale").clone();
    assert_eq!(refresh.current.len(), 1);
    let refreshed = &refresh.current[0];
    assert_eq!(refreshed.conflict_id, shown.conflict_id);
    assert_ne!(
        refreshed.mine.as_ref().unwrap().version_id,
        shown.local_version_id
    );
    assert_eq!(
        refreshed.theirs.as_ref().unwrap().version_id,
        shown.remote_version_id
    );
    assert_eq!(
        b.body("shared").await.as_deref(),
        Some("typed while the conflict screen was open")
    );
    assert_eq!(b.open_conflicts().await, 1);
    let mut conn = b.pool().acquire().await.unwrap();
    for version in [
        &shown.remote_version_id,
        &refreshed.mine.as_ref().unwrap().version_id,
    ] {
        assert!(load_payload(&mut conn, version).await.unwrap().is_some());
    }
    drop(conn);

    let fresh = current(&b, &shown.conflict_id).await;
    let outcome = choose(&b, &fresh, Choice::Mine).await;
    assert!(outcome.resolution().is_some());
    assert_eq!(b.open_conflicts().await, 0);
    pull_between(&a, &b).await.unwrap();
    assert_eq!(
        a.body("shared").await.as_deref(),
        Some("typed while the conflict screen was open")
    );
}

#[tokio::test]
async fn a_remote_branch_that_moved_on_makes_the_choice_stale_and_keeps_the_old_branch() {
    let (a, b) = pair_with_both_edits().await;
    let shown = only_conflict(&b).await;
    a.set_body("shared", "second edit on a").await;
    pull_between(&b, &a).await.unwrap();

    let outcome = choose(&b, &shown, Choice::Mine).await;

    let refresh = outcome.refresh().expect("stale").clone();
    assert_eq!(refresh.current.len(), 1);
    assert_eq!(refresh.current[0].conflict_id, shown.conflict_id);
    assert_ne!(
        refresh.current[0].theirs.as_ref().unwrap().version_id,
        shown.remote_version_id
    );
    assert_eq!(b.body("shared").await.as_deref(), Some("edited on b"));
    let mut conn = b.pool().acquire().await.unwrap();
    assert!(load_payload(&mut conn, &shown.remote_version_id)
        .await
        .unwrap()
        .is_some());
    drop(conn);

    let fresh = current(&b, &shown.conflict_id).await;
    resolved(&b, &fresh, Choice::Theirs).await;
    assert_eq!(b.body("shared").await.as_deref(), Some("second edit on a"));
}

#[tokio::test]
async fn a_choice_for_a_conflict_that_was_resolved_in_the_meantime_is_stale_and_empty() {
    let (_a, b) = pair_with_both_edits().await;
    let shown = only_conflict(&b).await;
    resolved(&b, &shown, Choice::Mine).await;

    let outcome = choose(&b, &shown, Choice::Theirs).await;

    let refresh = outcome.refresh().expect("stale");
    assert!(refresh.current.is_empty());
    assert_eq!(b.body("shared").await.as_deref(), Some("edited on b"));
}

#[tokio::test]
async fn an_unknown_conflict_is_an_error_not_a_stale_choice() {
    let (_a, b) = pair_with_both_edits().await;
    let found = only_conflict(&b).await;

    let outcome = resolve_plain(
        b.pool(),
        &b.id,
        Pick {
            conflict_id: "00000000000000000000000000000000",
            expected_local: &found.local_version_id,
            expected_remote: &found.remote_version_id,
            choice: Choice::Mine,
        },
    )
    .await;

    assert!(outcome.is_err());
    assert!(!matches!(outcome, Ok(Outcome::Stale { .. })));
}
