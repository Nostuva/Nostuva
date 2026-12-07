use super::fixture::*;
use crate::commands::spaces::protect::recover;
use crate::vault_files;

#[tokio::test]
async fn recovery_deletes_staged_files_that_no_manifest_row_claims() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::open(dir.path()).await;
    let orphan = vault_files::staged_path(&world.dirs.attachments, &"ab".repeat(16)).unwrap();
    vault_files::write_durably(&orphan, b"ciphertext nobody owns").unwrap();
    std::fs::write(orphan.with_file_name("not-an-object-id.tmp"), b"junk").unwrap();
    recover(&world.pool, &world.dirs).await.unwrap();
    assert!(!orphan.exists());
    assert_eq!(
        std::fs::read_dir(vault_files::staging_dir(&world.dirs.attachments))
            .unwrap()
            .count(),
        0
    );
}
