use super::fixture::*;

async fn memory_tag_rows(peer: &Peer, memory: &str) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT tag_name, tag_key FROM memory_tags WHERE memory_id = $1 ORDER BY tag_name",
    )
    .bind(memory)
    .fetch_all(peer.pool())
    .await
    .unwrap()
}

#[tokio::test]
async fn a_tag_spelled_in_another_case_on_the_other_device_ends_as_one_tag_key_row() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("on-a", "On A", "tagged Future").await;
    a.exec(
        "INSERT INTO tag_meta (tag_name, color, tag_key) VALUES ('Future', '#ff0000', 'future');
         INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key)
           VALUES ('on-a', 'Future', 'user', 'future');",
    )
    .await;
    b.add_note("on-b", "On B", "tagged future").await;
    b.exec(
        "INSERT INTO tag_meta (tag_name, color, tag_key) VALUES ('future', '#ff0000', 'future');
         INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key)
           VALUES ('on-b', 'future', 'user', 'future');",
    )
    .await;

    settle(&a, &b).await;

    for peer in [&a, &b] {
        assert_eq!(
            peer.count("SELECT COUNT(*) FROM tag_meta WHERE tag_key = 'future'")
                .await,
            1,
            "{} holds more than one row for the key",
            peer.name
        );
        assert_eq!(
            peer.count("SELECT COUNT(DISTINCT tag_key) FROM memory_tags")
                .await,
            1
        );
        assert_eq!(peer.memory_ids().await, vec!["on-a", "on-b"]);
        assert_eq!(peer.open_conflicts().await, 0);
        assert_eq!(peer.dirty_count().await, 0);
    }
    assert_eq!(memory_tag_rows(&a, "on-b").await.len(), 1);
    assert_eq!(memory_tag_rows(&b, "on-a").await.len(), 1);
}

#[tokio::test]
async fn one_memory_tagged_in_different_cases_on_the_two_devices_ends_with_one_tag_row_each() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "Shared", "body").await;
    settle(&a, &b).await;
    a.exec(
        "INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key)
           VALUES ('shared', 'Future', 'user', 'future');",
    )
    .await;
    b.exec(
        "INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key)
           VALUES ('shared', 'FUTURE', 'user', 'future');",
    )
    .await;

    settle(&a, &b).await;

    for peer in [&a, &b] {
        assert_eq!(memory_tag_rows(peer, "shared").await.len(), 1);
        assert_eq!(
            peer.count("SELECT COUNT(*) FROM tag_meta WHERE tag_key = 'future'")
                .await,
            1
        );
    }
}
