use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::commands::spaces::protect::protect_space;
use crate::commands::spaces::protect::tests::fixture::{
    only_vault_space, Seeded, SeededFile, World, PLAIN_SPACE_ID, VAULT_PASSWORD,
};
use crate::storage_paths::attachment_relpath;
use crate::vault_session::{unlock_space, Session, Sessions};
use std::sync::Arc;

pub const SHARED_CONTENT_MARKER: &[u8] = b"-file-bytes";
pub const SHARED_MEMORY: &str = "unprotected-1";
pub const PLAIN_MEMORY: &str = "plain-2";

pub struct Shared {
    pub _dir: TempDir,
    pub world: World,
    pub seeded: Seeded,
    pub file: SeededFile,
    pub sessions: Sessions,
    pub vault_space_id: String,
    pub plain_attachment_id: String,
}

impl Shared {
    pub async fn before_protecting() -> (TempDir, World, Seeded, SeededFile, String) {
        let dir = tempfile::tempdir().unwrap();
        let world = World::open(dir.path()).await;
        let seeded = world.seed_space(PLAIN_SPACE_ID, 1_000).await;
        let file = seeded
            .files
            .iter()
            .find(|file| file.attachment_id == seeded.shared_attachment_id)
            .unwrap()
            .clone_meta();
        let plain_attachment_id = add_plain_memory_with_file(&world).await;
        (dir, world, seeded, file, plain_attachment_id)
    }

    pub async fn legacy_held() -> Shared {
        let (dir, world, seeded, file, plain_attachment_id) = Self::before_protecting().await;
        protect_space(
            &world.pool,
            &world.dirs,
            world.protect_request(PLAIN_SPACE_ID),
        )
        .await
        .unwrap();
        let vault_space_id = only_vault_space(&world).await;
        let mut conn = world.pool.acquire().await.unwrap();
        crate::vault_locks::simulate_legacy_hold(&mut conn, &file.attachment_id, &vault_space_id)
            .await
            .unwrap();
        drop(conn);
        fs::remove_file(world.attachment_file(&file.relpath)).unwrap();
        crate::commands::spaces::protect::finish_after_commit(&world.pool, &world.dirs, &|_| {})
            .await
            .unwrap();
        Shared {
            _dir: dir,
            world,
            seeded,
            file,
            sessions: Sessions::default(),
            vault_space_id,
            plain_attachment_id,
        }
    }

    pub async fn unlock(&self) -> Arc<Session> {
        unlock_space(
            &self.sessions,
            &self.world.pool,
            &self.vault_space_id,
            VAULT_PASSWORD,
        )
        .await
        .unwrap()
    }
}

async fn add_plain_memory_with_file(world: &World) -> String {
    let bytes = b"PLAIN-ONLY-bytes that no vault holds ".repeat(20);
    let hash = hex::encode(Sha256::digest(&bytes));
    let relpath = attachment_relpath(&hash, "image/png");
    let path = world.attachment_file(&relpath);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, &bytes).unwrap();
    let attachment_id = "00000000000000000000000000000f01".to_string();
    sqlx::query(
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
         VALUES ($1, $2, 'image/png', $3, $4)",
    )
    .bind(&attachment_id)
    .bind(&hash)
    .bind(bytes.len() as i64)
    .bind(&relpath)
    .execute(&world.pool)
    .await
    .unwrap();
    world
        .execute(&format!(
            "INSERT INTO memories (id, type, title) VALUES ('{PLAIN_MEMORY}', 'image', 'plain only')"
        ))
        .await;
    world
        .execute(&format!(
            "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('{PLAIN_MEMORY}', '{attachment_id}')"
        ))
        .await;
    attachment_id
}

pub fn bytes_appear_under(root: &Path, needle: &[u8]) -> Vec<String> {
    let mut hits = Vec::new();
    collect(root, root, needle, &mut hits);
    hits.sort();
    hits
}

fn collect(root: &Path, dir: &Path, needle: &[u8], hits: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, needle, hits);
        } else if let Ok(bytes) = fs::read(&path) {
            if bytes.windows(needle.len()).any(|window| window == needle) {
                hits.push(
                    path.strip_prefix(root)
                        .unwrap_or(&path)
                        .display()
                        .to_string(),
                );
            }
        }
    }
}
