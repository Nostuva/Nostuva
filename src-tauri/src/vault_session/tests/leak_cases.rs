use super::world::{tree_fingerprint, Fixture};
use crate::vault_session::{detail_view, space_view, Session};

async fn browse_everything(fixture: &Fixture, session: &std::sync::Arc<Session>) -> usize {
    let view = space_view(session);
    let mut opened_media = 0;
    for card in &view.memories {
        let projected = session.projection.get(&card.id).unwrap();
        let detail = serde_json::to_string(&detail_view(session, projected)).unwrap();
        assert!(
            detail.to_lowercase().contains("sentinel-9f3a71c2"),
            "{} did not decrypt into the projection",
            card.kind
        );
        let title_query = card.title.clone().unwrap_or_default();
        if !title_query.is_empty() {
            let found = session.projection.search(&format!("\"{title_query}\""));
            assert!(found
                .iter()
                .any(|(memory, _)| memory.aggregate.memory.id == card.id));
        }
        for attachment in &card.attachments {
            let slice = session
                .read_media(&fixture.context(), &attachment.id, None)
                .await
                .unwrap();
            let original = fixture.original_bytes_of(&attachment.content_hash);
            assert_eq!(&slice.bytes[..], &original[..]);
            if String::from_utf8_lossy(&slice.bytes)
                .to_lowercase()
                .contains("sentinel")
            {
                opened_media += 1;
            }
        }
    }
    opened_media
}

#[tokio::test]
async fn no_sentinel_reaches_the_data_tree_while_unlocked_or_after_relock() {
    let fixture = Fixture::sealed().await;
    assert_eq!(
        fixture.world.sentinel_hits(),
        Vec::<String>::new(),
        "before unlock"
    );

    let session = fixture.unlock().await;
    let opened_media = browse_everything(&fixture, &session).await;
    assert!(opened_media >= 6);
    assert_eq!(
        fixture.world.sentinel_hits(),
        Vec::<String>::new(),
        "while unlocked"
    );

    fixture.sessions.release_all();
    assert_eq!(
        fixture.world.sentinel_hits(),
        Vec::<String>::new(),
        "after relock"
    );
}

#[tokio::test]
async fn unlock_browse_search_and_media_write_no_file_at_all() {
    let fixture = Fixture::sealed().await;
    let before = tree_fingerprint(&fixture.world.root);

    let session = fixture.unlock().await;
    browse_everything(&fixture, &session).await;
    let while_unlocked = tree_fingerprint(&fixture.world.root);
    fixture.sessions.release_all();
    let after_relock = tree_fingerprint(&fixture.world.root);

    assert_eq!(before, while_unlocked);
    assert_eq!(before, after_relock);
}

#[tokio::test]
async fn unlock_leaves_the_database_rows_and_vault_tables_untouched() {
    let fixture = Fixture::sealed().await;
    let pool = &fixture.world.pool;
    let snapshot = || async {
        let blobs: Vec<(String, i64)> =
            sqlx::query_as("SELECT blob_id, length(bytes) FROM vault_blobs ORDER BY blob_id")
                .fetch_all(pool)
                .await
                .unwrap();
        let memories: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories")
            .fetch_one(pool)
            .await
            .unwrap();
        let fts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories_fts")
            .fetch_one(pool)
            .await
            .unwrap();
        let spaces: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM spaces")
            .fetch_one(pool)
            .await
            .unwrap();
        (blobs, memories, fts, spaces)
    };
    let before = snapshot().await;

    let session = fixture.unlock().await;
    browse_everything(&fixture, &session).await;

    assert_eq!(before, snapshot().await);
}

#[tokio::test]
async fn the_byte_search_does_see_a_plaintext_cache_file_when_one_exists() {
    let fixture = Fixture::sealed().await;
    let cache = fixture.world.root.join("cache/plaintext-copy.bin");
    std::fs::write(&cache, b"... SENTINEL-9f3a71c2 ...").unwrap();

    let hits = fixture.world.sentinel_hits();

    assert_eq!(hits.len(), 1);
    assert!(hits[0].contains("plaintext-copy.bin"));
}
