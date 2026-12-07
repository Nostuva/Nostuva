use super::fixture::*;

async fn tag_tables(peer: &Peer) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    let queries = [
        "SELECT 'tag_meta|' || tag_key || '|' || tag_name || '|' || COALESCE(color, '') || '|' || COALESCE(icon, '') \
         || '|' || COALESCE(system_behavior, '') FROM tag_meta",
        "SELECT 'memory_tags|' || memory_id || '|' || added_by || '|' || tag_key || '|' || tag_name FROM memory_tags",
        "SELECT 'space_locked_tags|' || space_id || '|' || tag_key || '|' || tag_name FROM space_locked_tags",
    ];
    for query in queries {
        let found: Vec<String> = sqlx::query_scalar(query)
            .fetch_all(peer.pool())
            .await
            .unwrap();
        rows.extend(found);
    }
    rows.sort();
    rows
}

async fn spellings_of(peer: &Peer, key: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT tag_name FROM (
           SELECT tag_name FROM tag_meta WHERE tag_key = $1
           UNION SELECT tag_name FROM memory_tags WHERE tag_key = $1
           UNION SELECT tag_name FROM space_locked_tags WHERE tag_key = $1
         ) ORDER BY tag_name",
    )
    .bind(key)
    .fetch_all(peer.pool())
    .await
    .unwrap()
}

async fn tag_memory(peer: &Peer, memory: &str, spelling: &str) {
    sqlx::query(
        "INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key) VALUES ($1, $2, 'user', $3)",
    )
    .bind(memory)
    .bind(spelling)
    .bind(crate::tags::tag_key(spelling))
    .execute(peer.pool())
    .await
    .unwrap();
}

async fn lock_tag(peer: &Peer, space: &str, spelling: &str) {
    sqlx::query("INSERT INTO space_locked_tags (space_id, tag_name, tag_key) VALUES ($1, $2, $3)")
        .bind(space)
        .bind(spelling)
        .bind(crate::tags::tag_key(spelling))
        .execute(peer.pool())
        .await
        .unwrap();
}

async fn assert_one_shared_spelling(a: &Peer, b: &Peer, key: &str) -> String {
    let on_a = spellings_of(a, key).await;
    let on_b = spellings_of(b, key).await;
    assert_eq!(on_a.len(), 1, "device a holds {on_a:?} for {key}");
    assert_eq!(on_a, on_b, "the devices disagree on the spelling of {key}");
    assert_eq!(tag_tables(a).await, tag_tables(b).await);
    on_a.into_iter().next().unwrap()
}

async fn assert_quiet(a: &Peer, b: &Peer) {
    for peer in [a, b] {
        assert_eq!(peer.open_conflicts().await, 0, "{}", peer.name);
        assert_eq!(peer.dirty_count().await, 0, "{}", peer.name);
    }
}

#[tokio::test]
async fn memories_tagged_in_different_case_on_two_devices_settle_on_one_spelling() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("on-a", "On A", "tagged Future").await;
    tag_memory(&a, "on-a", "Future").await;
    b.add_note("on-b", "On B", "tagged future").await;
    tag_memory(&b, "on-b", "future").await;

    settle(&a, &b).await;

    assert_eq!(assert_one_shared_spelling(&a, &b, "future").await, "Future");
    assert_quiet(&a, &b).await;
    for id in ["on-a", "on-b"] {
        assert_eq!(a.aggregate_bytes(id).await, b.aggregate_bytes(id).await);
    }
}

#[tokio::test]
async fn later_edits_keep_the_libraries_byte_identical() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("on-a", "On A", "tagged Future").await;
    tag_memory(&a, "on-a", "Future").await;
    b.add_note("on-b", "On B", "tagged future").await;
    tag_memory(&b, "on-b", "future").await;
    settle(&a, &b).await;

    a.set_body("on-b", "edited on a").await;
    b.set_body("on-a", "edited on b").await;
    settle(&a, &b).await;

    assert_one_shared_spelling(&a, &b, "future").await;
    assert_quiet(&a, &b).await;
    for id in ["on-a", "on-b"] {
        assert_eq!(a.aggregate_bytes(id).await, b.aggregate_bytes(id).await);
    }
}

#[tokio::test]
async fn one_memory_tagged_in_different_case_on_both_devices_is_not_a_conflict() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "Shared", "body").await;
    settle(&a, &b).await;
    tag_memory(&a, "shared", "Future").await;
    tag_memory(&b, "shared", "FUTURE").await;

    settle(&a, &b).await;

    assert_quiet(&a, &b).await;
    assert_eq!(assert_one_shared_spelling(&a, &b, "future").await, "FUTURE");
    assert_eq!(
        a.aggregate_bytes("shared").await,
        b.aggregate_bytes("shared").await
    );
}

#[tokio::test]
async fn a_real_content_conflict_on_the_same_memory_still_conflicts() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "Shared", "base").await;
    settle(&a, &b).await;
    tag_memory(&a, "shared", "Future").await;
    tag_memory(&b, "shared", "FUTURE").await;
    a.set_body("shared", "edited on a").await;
    b.set_body("shared", "edited on b").await;

    settle(&a, &b).await;

    for peer in [&a, &b] {
        let memory_conflicts = peer
            .count(
                "SELECT COUNT(*) FROM sync_conflicts WHERE status = 'open' AND resource_kind = 'memory'",
            )
            .await;
        assert_eq!(memory_conflicts, 1, "{}", peer.name);
        let tag_conflicts = peer
            .count(
                "SELECT COUNT(*) FROM sync_conflicts WHERE status = 'open' AND resource_kind = 'tag'",
            )
            .await;
        assert_eq!(tag_conflicts, 0, "{}", peer.name);
    }
}

#[tokio::test]
async fn locked_tags_spelled_in_different_case_share_one_spelling_without_a_conflict() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.exec(
        "INSERT INTO spaces (id, name, slug, query_string, created_at, updated_at)
         VALUES ('vault', 'Vault', 'vault', '', 1700000000000, 1700000000000)",
    )
    .await;
    settle(&a, &b).await;
    lock_tag(&a, "vault", "Secret").await;
    lock_tag(&b, "vault", "SECRET").await;

    settle(&a, &b).await;

    assert_eq!(assert_one_shared_spelling(&a, &b, "secret").await, "SECRET");
    assert_quiet(&a, &b).await;
    for peer in [&a, &b] {
        assert_eq!(
            peer.count("SELECT COUNT(*) FROM space_locked_tags WHERE space_id = 'vault'")
                .await,
            1
        );
    }
}

#[tokio::test]
async fn a_deliberate_casing_survives_against_a_plain_lowercase_spelling() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("on-a", "On A", "x").await;
    tag_memory(&a, "on-a", "iOS").await;
    b.add_note("on-b", "On B", "y").await;
    tag_memory(&b, "on-b", "ios").await;

    settle(&a, &b).await;

    assert_eq!(assert_one_shared_spelling(&a, &b, "ios").await, "iOS");
    assert_quiet(&a, &b).await;
}

#[tokio::test]
async fn a_tag_used_on_one_device_arrives_with_its_spelling() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("on-a", "On A", "x").await;
    tag_memory(&a, "on-a", "iOS").await;

    settle(&a, &b).await;

    assert_eq!(assert_one_shared_spelling(&a, &b, "ios").await, "iOS");
    assert_quiet(&a, &b).await;
}

#[tokio::test]
async fn different_colors_on_the_same_tag_still_open_a_tag_conflict() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.exec(
        "INSERT INTO tag_meta (tag_name, color, tag_key) VALUES ('Future', '#ff0000', 'future')",
    )
    .await;
    b.exec(
        "INSERT INTO tag_meta (tag_name, color, tag_key) VALUES ('future', '#0000ff', 'future')",
    )
    .await;

    settle(&a, &b).await;

    for peer in [&a, &b] {
        let tag_conflicts = peer
            .count(
                "SELECT COUNT(*) FROM sync_conflicts WHERE status = 'open' AND resource_kind = 'tag'",
            )
            .await;
        assert_eq!(tag_conflicts, 1, "{}", peer.name);
    }
}

#[tokio::test]
async fn three_devices_agree_whatever_order_they_meet_in() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let c = Peer::new("device-c").await;
    for (peer, id, spelling) in [
        (&a, "on-a", "Future"),
        (&b, "on-b", "FUTURE"),
        (&c, "on-c", "future"),
    ] {
        peer.add_note(id, id, "x").await;
        tag_memory(peer, id, spelling).await;
    }

    for _ in 0..2 {
        sync_both(&a, &b).await;
        sync_both(&b, &c).await;
        sync_both(&c, &a).await;
    }
    settle(&a, &b).await;
    settle(&b, &c).await;

    assert_eq!(assert_one_shared_spelling(&a, &b, "future").await, "FUTURE");
    assert_eq!(assert_one_shared_spelling(&b, &c, "future").await, "FUTURE");
    assert_quiet(&a, &b).await;
    assert_quiet(&b, &c).await;
}
