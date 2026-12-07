use std::sync::Arc;

use tempfile::TempDir;

use super::lab::{memory_in, Lab};
use crate::commands::spaces::protect::tests::fixture::{s, Seeded, World, VAULT_PASSWORD};
use crate::sync::exchange::tests::fixture::pull_contexts;
use crate::sync::exchange::SyncContext;
use crate::sync::resolution::{Choice, ConflictEntry, Outcome, Pick};
use crate::sync::versions::DeviceId;
use crate::vault_conflicts::{detect_on_unlock, list_protected};
use crate::vault_session::{unlock_space, Session, Sessions};
use crate::vault_write::{
    delete_trashed, resolve_protected, save_memory, trash_memories, MemoryDraft, WriteContext,
};

pub struct Replica {
    pub _dir: TempDir,
    pub world: World,
    pub sessions: Sessions,
    pub device: DeviceId,
    pub vault_id: String,
}

pub struct Trio {
    pub a: Replica,
    pub b: Replica,
    pub c: Replica,
    seeded: Seeded,
}

impl Trio {
    pub async fn new() -> Trio {
        Self::new_after(&[]).await
    }

    pub async fn new_after(prepare: &[String]) -> Trio {
        let Lab {
            _dir,
            world,
            seeded,
            sessions,
            device,
            vault_id,
        } = Lab::protected_after(prepare).await;
        let a = Replica {
            _dir,
            world,
            sessions,
            device,
            vault_id,
        };
        let b = Replica::empty("test-device-b", &a.vault_id).await;
        let c = Replica::empty("test-device-c", &a.vault_id).await;
        let trio = Trio { a, b, c, seeded };
        trio.b.pull_from(&trio.a).await;
        trio.c.pull_from(&trio.a).await;
        trio
    }

    pub fn memory_id(&self, kind: &str) -> String {
        self.seeded
            .kinds
            .iter()
            .find(|(candidate, _)| candidate == kind)
            .unwrap_or_else(|| panic!("no seeded memory of kind {kind}"))
            .1
            .clone()
    }
}

impl Replica {
    async fn empty(device: &str, vault_id: &str) -> Replica {
        let dir = tempfile::tempdir().unwrap();
        let world = World::open(dir.path()).await;
        Replica {
            _dir: dir,
            world,
            sessions: Sessions::default(),
            device: DeviceId::parse(device).unwrap(),
            vault_id: vault_id.to_string(),
        }
    }

    pub fn ctx(&self) -> WriteContext<'_> {
        WriteContext {
            pool: &self.world.pool,
            dirs: &self.world.dirs,
            device: &self.device,
        }
    }

    pub fn sync_context(&self) -> SyncContext {
        SyncContext::new(
            self.world.pool.clone(),
            self.device.clone(),
            self.world.dirs.attachments.clone(),
        )
    }

    pub async fn pull_from(&self, other: &Replica) {
        pull_contexts(&self.sync_context(), &other.sync_context())
            .await
            .expect("the pull completes");
    }

    pub async fn exchange_with(&self, other: &Replica) {
        self.pull_from(other).await;
        other.pull_from(self).await;
    }

    pub async fn unlock(&self) -> Arc<Session> {
        let session = unlock_space(
            &self.sessions,
            &self.world.pool,
            &self.vault_id,
            VAULT_PASSWORD,
        )
        .await
        .unwrap();
        detect_on_unlock(&self.world.pool, &self.device, &session)
            .await
            .unwrap();
        session
    }

    pub async fn unlock_without_detection(&self) -> Arc<Session> {
        unlock_space(
            &self.sessions,
            &self.world.pool,
            &self.vault_id,
            VAULT_PASSWORD,
        )
        .await
        .unwrap()
    }

    pub fn relock(&self) {
        self.sessions.release_all();
    }

    pub async fn reunlock(&self) -> Arc<Session> {
        self.relock();
        self.unlock().await
    }

    pub fn session(&self) -> Arc<Session> {
        self.sessions.get(&self.vault_id, None).unwrap()
    }

    pub async fn edit(&self, memory_id: &str, label: &str) {
        let mut aggregate = memory_in(&self.session(), memory_id);
        aggregate.memory.title = Some(s(&format!("{label}-title")));
        aggregate.memory.body = Some(s(&format!("{label}-body")));
        save_memory(
            &self.ctx(),
            &self.sessions,
            &self.vault_id,
            None,
            MemoryDraft {
                aggregate,
                new_files: Vec::new(),
                tag_spellings: Vec::new(),
            },
        )
        .await
        .expect("the edit is sealed");
    }

    pub async fn delete(&self, memory_id: &str) {
        let ids = [memory_id.to_string()];
        trash_memories(&self.ctx(), &self.sessions, &self.vault_id, None, &ids)
            .await
            .expect("the trash move is sealed");
        delete_trashed(&self.ctx(), &self.sessions, &self.vault_id, None, &ids)
            .await
            .expect("the delete is sealed");
    }

    pub async fn conflict_rows(&self) -> i64 {
        self.world
            .count("SELECT COUNT(*) FROM vault_conflicts")
            .await
    }

    pub async fn blob_count(&self) -> i64 {
        self.world.count("SELECT COUNT(*) FROM vault_blobs").await
    }

    pub async fn entries(&self) -> Vec<ConflictEntry> {
        list_protected(&self.world.pool, &self.sessions, &self.device)
            .await
            .unwrap()
    }

    pub async fn only_entry(&self) -> ConflictEntry {
        let mut entries = self.entries().await;
        assert_eq!(entries.len(), 1, "expected exactly one conflict");
        entries.remove(0)
    }

    pub async fn choose(&self, entry: &ConflictEntry, choice: Choice) -> Outcome {
        self.try_choose(entry, choice)
            .await
            .expect("the choice is applied")
    }

    pub async fn try_choose(
        &self,
        entry: &ConflictEntry,
        choice: Choice,
    ) -> crate::sync::resolution::ResolutionResult<Outcome> {
        resolve_protected(
            &self.ctx(),
            &self.sessions,
            &self.vault_id,
            None,
            Pick {
                conflict_id: &entry.conflict_id,
                expected_local: &entry.mine.as_ref().unwrap().version_id,
                expected_remote: &entry.theirs.as_ref().unwrap().version_id,
                choice,
            },
        )
        .await
    }

    pub fn title_of(&self, memory_id: &str) -> Option<String> {
        self.session()
            .projection
            .get(memory_id)
            .and_then(|memory| memory.aggregate.memory.title.clone())
    }

    pub fn shows(&self, memory_id: &str) -> bool {
        self.session().projection.get(memory_id).is_some()
    }

    pub fn leaks(&self) -> Vec<String> {
        self.world.sentinel_hits()
    }
}
