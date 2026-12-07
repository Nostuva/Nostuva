use super::fixture::{
    bytes_appear_under, Shared, PLAIN_MEMORY, SHARED_CONTENT_MARKER, SHARED_MEMORY,
};
use crate::vault_locks::{
    attachment_lock, ensure_attachment_open, ensure_memory_open, hash_lock, memory_lock, Lock,
    LOCKED_MESSAGE,
};

#[tokio::test]
async fn an_attachment_a_vault_seals_stays_locked_while_a_plain_memory_still_uses_it() {
    let shared = Shared::legacy_held().await;
    let pool = &shared.world.pool;

    let expected = Lock::Sealed {
        vault_space_id: shared.vault_space_id.clone(),
    };
    assert_eq!(
        attachment_lock(pool, &shared.file.attachment_id)
            .await
            .unwrap(),
        expected
    );
    assert_eq!(
        hash_lock(pool, &shared.file.content_hash).await.unwrap(),
        expected
    );
    assert_eq!(memory_lock(pool, SHARED_MEMORY).await.unwrap(), expected);
    assert_eq!(
        ensure_attachment_open(pool, &shared.file.attachment_id).await,
        Err(LOCKED_MESSAGE.to_string())
    );
    assert_eq!(
        ensure_memory_open(pool, SHARED_MEMORY).await,
        Err(LOCKED_MESSAGE.to_string())
    );
}

#[tokio::test]
async fn an_attachment_no_vault_holds_stays_open() {
    let shared = Shared::legacy_held().await;
    let pool = &shared.world.pool;

    assert_eq!(
        attachment_lock(pool, &shared.plain_attachment_id)
            .await
            .unwrap(),
        Lock::Open
    );
    assert_eq!(memory_lock(pool, PLAIN_MEMORY).await.unwrap(), Lock::Open);
    assert_eq!(
        ensure_attachment_open(pool, &shared.plain_attachment_id).await,
        Ok(())
    );
    assert_eq!(ensure_memory_open(pool, PLAIN_MEMORY).await, Ok(()));
    assert_eq!(
        memory_lock(pool, "no-such-memory").await.unwrap(),
        Lock::Open
    );
}

#[tokio::test]
async fn the_plaintext_of_a_shared_attachment_leaves_the_disk_and_the_database() {
    let shared = Shared::legacy_held().await;
    let world = &shared.world;

    assert!(!world.attachment_file(&shared.file.relpath).exists());
    assert_eq!(
        bytes_appear_under(&world.root, SHARED_CONTENT_MARKER),
        Vec::<String>::new()
    );
    assert_eq!(
        world.count("SELECT COUNT(*) FROM attachment_thumbs").await,
        0
    );
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM vault_conversion_scrub")
            .await,
        0
    );
    assert_eq!(
        world
            .count(&format!(
                "SELECT COUNT(*) FROM attachments WHERE id = '{}'",
                shared.file.attachment_id
            ))
            .await,
        1,
        "the plain memory keeps its link to the attachment"
    );
    assert_eq!(
        world
            .count(&format!(
                "SELECT COUNT(*) FROM memory_attachments WHERE memory_id = '{SHARED_MEMORY}'"
            ))
            .await,
        1
    );
}

#[tokio::test]
async fn the_plain_memory_keeps_the_file_the_vault_does_not_hold() {
    let shared = Shared::legacy_held().await;
    let world = &shared.world;

    let plain_path: String =
        sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE id = $1")
            .bind(&shared.plain_attachment_id)
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert!(world.attachment_file(&plain_path).is_file());
}

#[tokio::test]
async fn a_backup_lists_the_held_row_without_looking_for_its_file() {
    let shared = Shared::legacy_held().await;

    let paths = crate::commands::backup::attachment_paths(
        &shared.world.pool,
        &shared.world.dirs.attachments,
    )
    .await
    .unwrap();

    assert!(!paths.contains(&shared.file.relpath));
}
