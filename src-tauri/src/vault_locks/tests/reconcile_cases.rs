use std::fs;

use super::fixture::{bytes_appear_under, Shared};
use crate::vault_locks::{attachment_lock, repair_plain_files_of_session, Lock};

#[tokio::test]
async fn a_later_plain_import_stays_readable_when_legacy_holds_are_repaired() {
    let shared = Shared::legacy_held().await;
    let world = &shared.world;
    let sealed = &shared.seeded.files[1];
    let relpath = crate::storage_paths::attachment_relpath(&sealed.content_hash, "image/png");
    let path = world.attachment_file(&relpath);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, &sealed.bytes).unwrap();
    sqlx::query(
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
         VALUES ('00000000000000000000000000000f02', $1, 'image/png', $2, $3)",
    )
    .bind(&sealed.content_hash)
    .bind(sealed.bytes.len() as i64)
    .bind(&relpath)
    .execute(&world.pool)
    .await
    .unwrap();
    world
        .execute("INSERT INTO memories (id, type, title) VALUES ('late-import', 'image', 'imported later')")
        .await;
    world
        .execute("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('late-import', '00000000000000000000000000000f02')")
        .await;
    assert_eq!(
        attachment_lock(&world.pool, "00000000000000000000000000000f02")
            .await
            .unwrap(),
        Lock::Open
    );

    let session = shared.unlock().await;
    let held = repair_plain_files_of_session(&world.pool, &world.dirs, &session)
        .await
        .unwrap();

    assert_eq!(held, 1);
    assert_eq!(
        attachment_lock(&world.pool, "00000000000000000000000000000f02")
            .await
            .unwrap(),
        Lock::Open
    );
    assert!(path.exists());
    assert_eq!(
        bytes_appear_under(&world.root, &sealed.bytes[..40]),
        vec![path
            .strip_prefix(&world.root)
            .unwrap()
            .display()
            .to_string()]
    );
    let again = repair_plain_files_of_session(&world.pool, &world.dirs, &session)
        .await
        .unwrap();
    assert_eq!(again, 0);
}
