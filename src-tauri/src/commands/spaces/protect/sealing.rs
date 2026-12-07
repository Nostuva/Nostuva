use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;

use super::error::{ProtectError, ProtectResult};
use super::source::{attachment_source, load_memory, owned_memory_ids, read_if_present};
use crate::aggregate::{
    read_space_descriptor, read_tag_descriptor, FileRecord, FileThumbnailRecord, MemoryAggregateV1,
    Package, TagDescriptorV1,
};
use crate::sync::versions::{DeviceId, VersionVector};
use crate::vault::{
    seal_memory, seal_profile, KdfParams, ObjectDigest, ObjectId, ObjectRef, ObjectRole,
    SealedHeaderV1, SealedMemory, SealedProfile, SpaceId, SpaceKeyDescriptor, UnlockedSpace,
    VaultError, HEADER_FORMAT,
};
use crate::vault_files;
use crate::vault_session::Sessions;
use crate::vault_stream::{seal_source_to_file, OriginalSource};
use crate::vault_write::{find_held_original, HeldLookup};

pub struct SealSettings<'a> {
    pub attachments_dir: &'a Path,
    pub sessions: &'a Sessions,
    pub device: &'a DeviceId,
    pub kdf: KdfParams,
    pub now_ms: i64,
    pub exact_matches: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Revision {
    pub kind: &'static str,
    pub resource_id: String,
    pub revision: i64,
}

pub struct StagedObject {
    pub header: Vec<u8>,
    pub digest: ObjectDigest,
}

pub struct SealedSpace {
    pub space_id: String,
    pub vault_space_id: SpaceId,
    pub descriptor: SpaceKeyDescriptor,
    pub blobs: Vec<Vec<u8>>,
    pub objects: Vec<StagedObject>,
    pub owned_memory_ids: Vec<String>,
    pub attachment_ids: BTreeSet<String>,
    pub tag_keys: BTreeSet<String>,
    pub revisions: Vec<Revision>,
    pub missing_files: usize,
    pub private_state_required: bool,
    pub external_history_ids: Vec<String>,
    pub device: DeviceId,
}

struct SealedFile {
    original: ObjectRef,
    thumbnail: Option<ObjectRef>,
    adopted_thumbnail: Option<FileThumbnailRecord>,
}

struct Sealer<'a> {
    settings: &'a SealSettings<'a>,
    unlocked: Arc<UnlockedSpace>,
    files: BTreeMap<String, Option<SealedFile>>,
    objects: Vec<StagedObject>,
    attachment_ids: BTreeSet<String>,
    missing_files: usize,
    private_membership: Option<crate::vault::private_membership::PrivateMembership>,
}

pub async fn seal_space(
    conn: &mut SqliteConnection,
    space_id: &str,
    password: &str,
    settings: &SealSettings<'_>,
) -> ProtectResult<SealedSpace> {
    let vault_space_id = choose_vault_space_id(conn, space_id).await?;
    let (descriptor, unlocked) = derive_descriptor(vault_space_id, password, settings.kdf).await?;
    let owned = owned_memory_ids(conn, space_id).await?;
    let revisions = read_revisions(conn, space_id, &owned).await?;
    let external_history_ids = super::privacy::external_history_ids(conn, space_id, &owned).await?;
    super::privacy::require_resolved(conn, &external_history_ids).await?;

    let text: String = sqlx::query_scalar("SELECT query_string FROM spaces WHERE id = ?")
        .bind(space_id)
        .fetch_one(&mut *conn)
        .await?;
    let automatic = crate::automatic_spaces::query::SavedQuery::is_automatic(&text);
    let mut private_membership =
        automatic.then(crate::vault::private_membership::PrivateMembership::default);
    if let Some(state) = private_membership.as_mut() {
        state.removed = sqlx::query_scalar::<_, String>(
            "SELECT memory_id FROM space_memory_removals WHERE space_id = ?",
        )
        .bind(space_id)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect();
        state.manual = sqlx::query_scalar::<_, String>(
            "SELECT memory_id FROM space_memories WHERE space_id = ?",
        )
        .bind(space_id)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect();
    }
    let mut sealer = Sealer {
        settings,
        unlocked: Arc::new(unlocked),
        files: BTreeMap::new(),
        objects: Vec::new(),
        attachment_ids: BTreeSet::new(),
        missing_files: 0,
        private_membership,
    };
    let mut tag_keys = BTreeSet::new();
    let mut blobs = Vec::with_capacity(owned.len() + 1);
    for memory_id in &owned {
        let mut aggregate = load_memory(conn, memory_id).await?;
        if !aggregate.space_removals.is_empty() {
            sealer
                .private_membership
                .get_or_insert_default()
                .remember_plain_removals(&aggregate);
        }
        if let Some(state) = sealer.private_membership.as_mut().filter(|_| automatic) {
            if !state.manual.contains(memory_id) && !settings.exact_matches.contains(memory_id) {
                state.meaning.insert(memory_id.clone());
            }
        }
        retarget_space_references(&mut aggregate, space_id, vault_space_id);
        if automatic
            && !aggregate
                .space_memberships
                .iter()
                .any(|row| row.space_id == vault_space_id.to_hex())
        {
            aggregate
                .space_memberships
                .push(crate::aggregate::SpaceMembershipRecord {
                    space_id: vault_space_id.to_hex(),
                    position: None,
                    added_at: aggregate.memory.created_at,
                });
        }
        tag_keys.extend(aggregate.tags.iter().map(|tag| tag.tag_key.clone()));
        let object_refs = sealer.seal_files(conn, &mut aggregate).await?;
        blobs.push(seal_memory_blob(
            &sealer.unlocked,
            settings,
            aggregate,
            object_refs,
        )?);
    }
    blobs
        .push(seal_profile_blob(conn, space_id, &mut sealer, vault_space_id, &mut tag_keys).await?);
    Ok(SealedSpace {
        space_id: space_id.to_string(),
        vault_space_id,
        descriptor,
        blobs,
        objects: sealer.objects,
        owned_memory_ids: owned,
        attachment_ids: sealer.attachment_ids,
        tag_keys,
        revisions,
        missing_files: sealer.missing_files,
        private_state_required: sealer.private_membership.is_some(),
        external_history_ids,
        device: settings.device.clone(),
    })
}

async fn choose_vault_space_id(
    conn: &mut SqliteConnection,
    space_id: &str,
) -> ProtectResult<SpaceId> {
    let Ok(candidate) = SpaceId::parse(space_id) else {
        return Ok(SpaceId::random());
    };
    let taken: Option<i64> = sqlx::query_scalar("SELECT 1 FROM vault_spaces WHERE space_id = $1")
        .bind(candidate.to_hex())
        .fetch_optional(&mut *conn)
        .await?;
    Ok(if taken.is_some() {
        SpaceId::random()
    } else {
        candidate
    })
}

async fn derive_descriptor(
    space_id: SpaceId,
    password: &str,
    kdf: KdfParams,
) -> ProtectResult<(SpaceKeyDescriptor, UnlockedSpace)> {
    let password = password.to_string();
    tokio::task::spawn_blocking(move || SpaceKeyDescriptor::create_for(space_id, &password, kdf))
        .await
        .map_err(|e| ProtectError::Crypto(e.to_string()))?
        .map_err(ProtectError::from)
}

fn retarget_space_references(aggregate: &mut MemoryAggregateV1, from: &str, to: SpaceId) {
    aggregate.space_removals.clear();
    let sealed_id = to.to_hex();
    for membership in &mut aggregate.space_memberships {
        if membership.space_id == from {
            membership.space_id = sealed_id.clone();
        }
    }
    for layout in &mut aggregate.space_layouts {
        if layout.space_id == from {
            layout.space_id = sealed_id.clone();
        }
    }
}

pub async fn read_revisions(
    conn: &mut SqliteConnection,
    space_id: &str,
    memory_ids: &[String],
) -> ProtectResult<Vec<Revision>> {
    let mut revisions = vec![revision(conn, "space", space_id).await?];
    for memory_id in memory_ids {
        revisions.push(revision(conn, "memory", memory_id).await?);
    }
    revisions.sort();
    Ok(revisions)
}

async fn revision(
    conn: &mut SqliteConnection,
    kind: &'static str,
    resource_id: &str,
) -> ProtectResult<Revision> {
    let revision: Option<i64> = sqlx::query_scalar(
        "SELECT local_revision FROM sync_resource_versions
         WHERE resource_kind = $1 AND resource_id = $2",
    )
    .bind(kind)
    .bind(resource_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(Revision {
        kind,
        resource_id: resource_id.to_string(),
        revision: revision.unwrap_or(0),
    })
}

fn seal_memory_blob(
    unlocked: &UnlockedSpace,
    settings: &SealSettings<'_>,
    aggregate: MemoryAggregateV1,
    object_refs: Vec<ObjectRef>,
) -> ProtectResult<Vec<u8>> {
    let content_hash = hex::encode(Sha256::digest(aggregate.encode()?));
    let header = SealedHeaderV1 {
        format: HEADER_FORMAT,
        memory_id: aggregate.memory.id.clone(),
        version_id: hex::encode(random_bytes::<16>()),
        origin_device: settings.device.as_str().to_string(),
        parents: Vec::new(),
        vector: VersionVector::from_entries([(settings.device.as_str().to_string(), 1)])
            .map_err(|e| ProtectError::Database(e.to_string()))?,
        version_created_at: settings.now_ms,
        memory_updated_at: aggregate.memory.updated_at,
        tombstone: false,
        content_hash: Some(content_hash),
        object_refs,
    };
    let sealed = seal_memory(
        unlocked,
        &SealedMemory {
            header,
            aggregate: Some(aggregate),
        },
    )?;
    Ok(sealed.bytes)
}

async fn seal_profile_blob(
    conn: &mut SqliteConnection,
    space_id: &str,
    sealer: &mut Sealer<'_>,
    vault_space_id: SpaceId,
    tag_keys: &mut BTreeSet<String>,
) -> ProtectResult<Vec<u8>> {
    let mut space = read_space_descriptor(conn, space_id)
        .await?
        .ok_or_else(|| ProtectError::UnknownSpace(space_id.to_string()))?;
    space.id = vault_space_id.to_hex();
    tag_keys.extend(space.locked_tags.iter().cloned());
    let mut object_refs = Vec::new();
    if let Some(image) = space.image.as_mut() {
        let attachment_id = image_attachment_id(conn, space_id).await?;
        let refs = sealer.seal_file(conn, &attachment_id, image).await?;
        object_refs.extend(refs);
    }
    let mut tags = Vec::new();
    for key in tag_keys.iter() {
        if let Some(tag) = read_tag_descriptor(conn, key).await? {
            if tag.system_behavior.is_none() {
                tags.push(tag);
            }
        }
    }
    space.hide_from_dashboard = false;
    let mut profile = SealedProfile::new(space, tags_without_duplicates(tags), object_refs);
    profile.private_membership = sealer.private_membership.clone();
    profile.record_revision(sealer.settings.device, None)?;
    Ok(seal_profile(&sealer.unlocked, &profile)?.bytes)
}

fn tags_without_duplicates(tags: Vec<TagDescriptorV1>) -> Vec<TagDescriptorV1> {
    let mut by_key = BTreeMap::new();
    for tag in tags {
        by_key.insert(tag.tag_key.clone(), tag);
    }
    by_key.into_values().collect()
}

async fn image_attachment_id(conn: &mut SqliteConnection, space_id: &str) -> ProtectResult<String> {
    let id: Option<String> =
        sqlx::query_scalar("SELECT image_attachment_id FROM spaces WHERE id = $1")
            .bind(space_id)
            .fetch_one(&mut *conn)
            .await?;
    id.ok_or_else(|| ProtectError::UnknownSpace(space_id.to_string()))
}

impl Sealer<'_> {
    async fn seal_files(
        &mut self,
        conn: &mut SqliteConnection,
        aggregate: &mut MemoryAggregateV1,
    ) -> ProtectResult<Vec<ObjectRef>> {
        let mut object_refs = Vec::new();
        for file in &mut aggregate.files {
            let attachment_id: String =
                sqlx::query_scalar("SELECT id FROM attachments WHERE content_hash = $1")
                    .bind(&file.content_hash)
                    .fetch_one(&mut *conn)
                    .await?;
            object_refs.extend(self.seal_file(conn, &attachment_id, file).await?);
        }
        Ok(object_refs)
    }

    async fn seal_file(
        &mut self,
        conn: &mut SqliteConnection,
        attachment_id: &str,
        file: &mut FileRecord,
    ) -> ProtectResult<Vec<ObjectRef>> {
        self.attachment_ids.insert(attachment_id.to_string());
        if !self.files.contains_key(&file.content_hash) {
            let sealed = self.seal_new_file(conn, attachment_id, file).await?;
            self.files.insert(file.content_hash.clone(), sealed);
        }
        let Some(sealed) = &self.files[&file.content_hash] else {
            return Ok(Vec::new());
        };
        if sealed.thumbnail.is_none() {
            file.thumbnail = None;
        } else if file.thumbnail.is_none() {
            file.thumbnail = sealed.adopted_thumbnail.clone();
        }
        Ok(std::iter::once(sealed.original.clone())
            .chain(sealed.thumbnail.clone())
            .collect())
    }

    async fn seal_new_file(
        &mut self,
        conn: &mut SqliteConnection,
        attachment_id: &str,
        file: &FileRecord,
    ) -> ProtectResult<Option<SealedFile>> {
        let (relpath, thumb_relpath) = storage_paths(conn, attachment_id).await?;
        let dir = self.settings.attachments_dir;
        let Some(source) = attachment_source(dir, &relpath)? else {
            return self.seal_held_file(conn, file).await;
        };
        let original = self
            .seal_source(ObjectRole::Original, &file.content_hash, source.clone())
            .await
            .map_err(|error| match error {
                ProtectError::Vault(VaultError::ContentMismatch) => {
                    ProtectError::ChecksumMismatch {
                        attachment_id: attachment_id.to_string(),
                    }
                }
                other => other,
            })?;
        let thumbnail = match (&file.thumbnail, thumb_relpath) {
            (Some(_), Some(thumb_relpath)) => match read_if_present(&dir.join(thumb_relpath))? {
                Some(bytes) => Some(
                    self.seal_source(
                        ObjectRole::Thumbnail,
                        &file.content_hash,
                        OriginalSource::Memory(Arc::new(bytes)),
                    )
                    .await?,
                ),
                None => None,
            },
            _ => None,
        };
        Ok(Some(SealedFile {
            original,
            thumbnail,
            adopted_thumbnail: None,
        }))
    }

    async fn seal_held_file(
        &mut self,
        conn: &mut SqliteConnection,
        file: &FileRecord,
    ) -> ProtectResult<Option<SealedFile>> {
        let borrowed =
            match find_held_original(conn, self.settings.sessions, &file.content_hash, None).await?
            {
                HeldLookup::NotHeld => {
                    self.missing_files += 1;
                    return Ok(None);
                }
                HeldLookup::Locked => return Err(ProtectError::HeldFileLocked),
                HeldLookup::Held(borrowed) => borrowed,
            };
        let dir = self.settings.attachments_dir;
        let source = borrowed
            .original_source(dir)
            .map_err(|e| ProtectError::Files(e.to_string()))?;
        let original = self
            .seal_source(ObjectRole::Original, &file.content_hash, source)
            .await?;
        let thumbnail_bytes = borrowed
            .thumbnail_bytes(dir)
            .await
            .map_err(|e| ProtectError::Files(e.to_string()))?;
        let thumbnail = match thumbnail_bytes {
            Some(bytes) => Some(
                self.seal_source(
                    ObjectRole::Thumbnail,
                    &file.content_hash,
                    OriginalSource::Memory(Arc::new(bytes)),
                )
                .await?,
            ),
            None => None,
        };
        Ok(Some(SealedFile {
            original,
            thumbnail,
            adopted_thumbnail: borrowed.record.thumbnail.clone(),
        }))
    }

    async fn seal_source(
        &mut self,
        role: ObjectRole,
        owner_content_hash: &str,
        source: OriginalSource,
    ) -> ProtectResult<ObjectRef> {
        let object_id = ObjectId::random();
        let plaintext_len = source.len();
        let unlocked = Arc::clone(&self.unlocked);
        let staged = vault_files::staged_path(self.settings.attachments_dir, &object_id.to_hex())?;
        let expected = (role == ObjectRole::Original).then(|| owner_content_hash.to_string());
        let sealed = tokio::task::spawn_blocking(move || {
            seal_source_to_file(
                &unlocked,
                object_id,
                role,
                &source,
                &staged,
                expected.as_deref(),
            )
        })
        .await
        .map_err(|e| ProtectError::Crypto(e.to_string()))??;
        self.objects.push(StagedObject {
            header: sealed.header,
            digest: sealed.digest,
        });
        Ok(ObjectRef {
            object_id,
            role,
            content_hash: owner_content_hash.to_string(),
            plaintext_len,
            ciphertext_len: sealed.digest.ciphertext_len,
            ciphertext_sha256: sealed.digest.ciphertext_sha256_hex(),
        })
    }
}

async fn storage_paths(
    conn: &mut SqliteConnection,
    attachment_id: &str,
) -> ProtectResult<(String, Option<String>)> {
    let relpath: String =
        sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE id = $1")
            .bind(attachment_id)
            .fetch_one(&mut *conn)
            .await?;
    let thumb: Option<String> = sqlx::query_scalar(
        "SELECT storage_relpath FROM attachment_thumbs WHERE attachment_id = $1",
    )
    .bind(attachment_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok((relpath, thumb))
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    rand::fill(&mut bytes);
    bytes
}

pub async fn is_still_unchanged(
    conn: &mut SqliteConnection,
    sealed: &SealedSpace,
) -> ProtectResult<bool> {
    let owned = owned_memory_ids(conn, &sealed.space_id).await?;
    let external = super::privacy::external_history_ids(conn, &sealed.space_id, &owned).await?;
    super::privacy::require_resolved(conn, &external).await?;
    if owned != sealed.owned_memory_ids || external != sealed.external_history_ids {
        return Ok(false);
    }
    let still_there: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM spaces WHERE id = $1)")
            .bind(&sealed.space_id)
            .fetch_one(&mut *conn)
            .await?;
    let now = read_revisions(conn, &sealed.space_id, &owned).await?;
    Ok(still_there && now == sealed.revisions)
}
