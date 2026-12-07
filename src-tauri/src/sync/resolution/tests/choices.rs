use super::fixture::*;
use crate::sync::exchange::tests::fixture::pull_between;
use crate::sync::resolution::Choice;

#[tokio::test]
async fn keep_mine_keeps_the_local_text_and_descends_from_both_heads() {
    let (a, b) = pair_with_both_edits().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Mine).await;

    assert_eq!(b.body("shared").await.as_deref(), Some("edited on b"));
    assert_eq!(b.open_conflicts().await, 0);
    let version = header(&b, &resolution.resolution_version_id).await;
    let mut expected = vec![
        found.local_version_id.clone(),
        found.remote_version_id.clone(),
    ];
    expected.sort();
    assert_eq!(version.parents, expected);
    assert!(version
        .vector
        .covers(&header(&b, &found.local_version_id).await.vector));
    assert!(version
        .vector
        .covers(&header(&b, &found.remote_version_id).await.vector));
    assert_eq!(
        head_of(&b, "shared").await.version_id,
        resolution.resolution_version_id
    );
    assert_eq!(b.dirty_count().await, 0);

    let into_a = pull_between(&a, &b).await.unwrap();
    assert_eq!(into_a.fast_forwarded, 1);
    assert_eq!(a.body("shared").await.as_deref(), Some("edited on b"));
    assert_eq!(a.open_conflicts().await, 0);
}

#[tokio::test]
async fn keep_theirs_replaces_the_local_text_with_the_other_branch() {
    let (a, b) = pair_with_both_edits().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Theirs).await;

    assert_eq!(b.body("shared").await.as_deref(), Some("edited on a"));
    assert_eq!(b.open_conflicts().await, 0);
    assert_eq!(resolution.copy_memory_id, None);
    let version = header(&b, &resolution.resolution_version_id).await;
    assert_eq!(version.parents.len(), 2);
    assert_eq!(b.dirty_count().await, 0);
    assert_eq!(
        b.aggregate_bytes("shared").await,
        a.aggregate_bytes("shared").await
    );

    pull_between(&a, &b).await.unwrap();
    assert_eq!(a.open_conflicts().await, 0);
    assert_eq!(a.body("shared").await.as_deref(), Some("edited on a"));
}

#[tokio::test]
async fn keep_both_keeps_the_local_memory_and_stores_the_other_branch_as_a_new_one() {
    let (a, b) = pair_with_both_edits().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Both).await;

    let copy_id = resolution.copy_memory_id.clone().expect("a copy was made");
    assert_ne!(copy_id, "shared");
    assert_eq!(b.body("shared").await.as_deref(), Some("edited on b"));
    assert_eq!(b.body(&copy_id).await.as_deref(), Some("edited on a"));
    assert_eq!(b.open_conflicts().await, 0);
    assert_eq!(b.dirty_count().await, 0);
    let copy_head = head_of(&b, &copy_id).await;
    assert!(copy_head.parents.is_empty());
    assert!(!copy_head.tombstone);

    let into_a = pull_between(&a, &b).await.unwrap();
    assert_eq!(into_a.fast_forwarded, 1);
    assert_eq!(into_a.inserted, 1);
    assert_eq!(a.body("shared").await.as_deref(), Some("edited on b"));
    assert_eq!(a.body(&copy_id).await.as_deref(), Some("edited on a"));
    assert_eq!(a.open_conflicts().await, 0);
}

#[tokio::test]
async fn the_remote_attachment_arrives_with_keep_theirs_and_is_copied_by_keep_both() {
    let (a, b) = shared_pair().await;
    let hash = a
        .add_file("shared", b"png bytes of the a branch", true)
        .await;
    a.set_body("shared", "edited on a").await;
    b.set_body("shared", "edited on b").await;
    exchange_both_ways(&a, &b).await;
    assert_eq!(
        b.file_bytes(&hash).as_deref(),
        Some(&b"png bytes of the a branch"[..])
    );
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Both).await;

    let copy_id = resolution.copy_memory_id.unwrap();
    assert_eq!(
        b.count(&format!(
            "SELECT COUNT(*) FROM memory_attachments WHERE memory_id = '{copy_id}'"
        ))
        .await,
        1
    );
    assert_eq!(
        b.count("SELECT COUNT(*) FROM memory_attachments WHERE memory_id = 'shared'")
            .await,
        0
    );
}

#[tokio::test]
async fn a_second_open_conflict_on_the_same_memory_keeps_the_branch_that_was_not_chosen() {
    let (a, b) = shared_pair().await;
    let c = crate::sync::exchange::tests::fixture::Peer::new("device-c").await;
    pull_between(&c, &a).await.unwrap();
    a.set_body("shared", "edited on a").await;
    b.set_body("shared", "edited on b").await;
    c.set_body("shared", "edited on c").await;
    pull_between(&b, &a).await.unwrap();
    pull_between(&b, &c).await.unwrap();
    assert_eq!(b.open_conflicts().await, 2);
    let mut conn = b.pool().acquire().await.unwrap();
    let open = crate::sync::versions::open_conflicts(&mut conn)
        .await
        .unwrap();
    drop(conn);
    let from_a = open
        .iter()
        .find(|found| found.peer == a.id)
        .expect("the conflict with a");
    let from_c = open
        .iter()
        .find(|found| found.peer == c.id)
        .expect("the conflict with c")
        .clone();

    let resolution = resolved(&b, from_a, Choice::Theirs).await;

    assert_eq!(b.body("shared").await.as_deref(), Some("edited on a"));
    assert_eq!(b.open_conflicts().await, 1);
    let remaining = current(&b, &from_c.conflict_id).await;
    assert!(remaining.is_open());
    assert_eq!(remaining.local_version_id, resolution.resolution_version_id);
    assert_eq!(remaining.remote_version_id, from_c.remote_version_id);
    let kept = crate::sync::versions::load_payload(
        &mut b.pool().acquire().await.unwrap(),
        &from_c.remote_version_id,
    )
    .await
    .unwrap();
    assert!(kept.is_some(), "the other branch's content is still stored");
}

#[tokio::test]
async fn pdf_annotation_conflicts_keep_each_layer_intact_for_mine_theirs_and_both() {
    use crate::commands::pdf_annotations::{load_layer, save_plain_layer};
    use crate::pdf_annotations::tests::{layer, seed_pdf, target};
    use crate::vault_session::Sessions;
    for choice in [Choice::Mine, Choice::Theirs, Choice::Both] {
        let a = crate::sync::exchange::tests::fixture::Peer::new("pdf-a").await;
        let b = crate::sync::exchange::tests::fixture::Peer::new("pdf-b").await;
        let original = seed_pdf(a.pool(), &a.attachments(), "shared").await;
        crate::sync::exchange::tests::fixture::settle(&a, &b).await;
        save_plain_layer(a.pool(), &a.attachments(), "shared", &original, None, &layer("layer-a").encode().unwrap()).await.unwrap();
        save_plain_layer(b.pool(), &b.attachments(), "shared", &original, None, &layer("layer-b").encode().unwrap()).await.unwrap();
        exchange_both_ways(&a, &b).await;
        let conflict = only_conflict(&b).await;
        let blocked = save_plain_layer(b.pool(), &b.attachments(), "shared", &original, None, &layer("unresolved").encode().unwrap()).await.unwrap_err();
        assert!(blocked.contains("Resolve this memory"));
        let resolution = resolved(&b, &conflict, choice).await;
        let expected = if choice == Choice::Theirs { layer("layer-a") } else { layer("layer-b") };
        let state = load_layer(b.pool(), &b.attachments(), &Sessions::default(), &target("shared", &original)).await.unwrap();
        assert_eq!(state.layer, Some(expected));
        if choice == Choice::Both {
            let copied = resolution.copy_memory_id.unwrap();
            let state = load_layer(b.pool(), &b.attachments(), &Sessions::default(), &target(&copied, &original)).await.unwrap();
            assert_eq!(state.layer, Some(layer("layer-a")));
        }
        let version = header(&b, &resolution.resolution_version_id).await;
        assert_eq!(version.parents.len(), 2);
        exchange_both_ways(&a, &b).await;
        assert_eq!(a.open_conflicts().await, 0);
        assert_eq!(b.open_conflicts().await, 0);
    }
}
