use std::sync::Arc;

use tempfile::TempDir;

use crate::commands::spaces::protect::protect_space;
use crate::commands::spaces::protect::tests::fixture::{
    only_vault_space, Seeded, World, HEX_SPACE_ID, VAULT_PASSWORD,
};
use crate::vault_session::error::SessionResult;
use crate::vault_session::{unlock_space, unlock_with_password, MediaContext, Session, Sessions};

pub struct Fixture {
    pub _dir: TempDir,
    pub world: World,
    pub seeded: Seeded,
    pub sessions: Sessions,
    pub vault_space_id: String,
}

impl Fixture {
    pub async fn sealed() -> Fixture {
        Fixture::sealed_with_backdrop("field").await
    }

    pub async fn sealed_with_backdrop(backdrop: &str) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let world = World::open(dir.path()).await;
        let seeded = world.seed_space_with_every_kind(HEX_SPACE_ID, 100).await;
        sqlx::query("UPDATE spaces SET backdrop = ? WHERE id = ?")
            .bind(backdrop)
            .bind(HEX_SPACE_ID)
            .execute(&world.pool)
            .await
            .unwrap();
        protect_space(
            &world.pool,
            &world.dirs,
            world.protect_request(HEX_SPACE_ID),
        )
        .await
        .unwrap();
        let vault_space_id = only_vault_space(&world).await;
        Fixture {
            _dir: dir,
            world,
            seeded,
            sessions: Sessions::default(),
            vault_space_id,
        }
    }

    pub async fn unlock(&self) -> Arc<Session> {
        unlock_with_password(&self.sessions, &self.world.pool, VAULT_PASSWORD)
            .await
            .unwrap()
            .expect("the synthetic password opens the space")
    }

    pub async fn unlock_by_id(&self, password: &str) -> SessionResult<Arc<Session>> {
        unlock_space(
            &self.sessions,
            &self.world.pool,
            &self.vault_space_id,
            password,
        )
        .await
    }

    pub fn context(&self) -> MediaContext<'_> {
        MediaContext {
            attachments_dir: &self.world.dirs.attachments,
        }
    }

    pub fn memory_id_of_kind(&self, kind: &str) -> String {
        self.seeded
            .kinds
            .iter()
            .find(|(candidate, _)| candidate == kind)
            .unwrap_or_else(|| panic!("no seeded memory of kind {kind}"))
            .1
            .clone()
    }

    pub fn original_bytes_of(&self, content_hash: &str) -> Vec<u8> {
        self.seeded
            .files
            .iter()
            .find(|file| file.content_hash == content_hash)
            .unwrap_or_else(|| panic!("no seeded file {content_hash}"))
            .bytes
            .clone()
    }
}

pub fn tree_fingerprint(
    root: &std::path::Path,
) -> std::collections::BTreeMap<String, (u64, String)> {
    use sha2::{Digest, Sha256};
    let mut out = std::collections::BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.to_string_lossy().ends_with("-shm") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            out.insert(
                relative,
                (bytes.len() as u64, hex::encode(Sha256::digest(&bytes))),
            );
        }
    }
    out
}
