use serde::Deserialize;
use sqlx::SqliteConnection;

use super::commit::{discard_staged, publish_staged, store, Prepared};
use super::files::{
    discard_staged_ids, presealed_file, seal_portable, staged_object_ids, verify_hash,
};
use super::now_ms;
use super::private_membership::prepare_profile;
use super::save::{open_write, referenced_media};
use super::seal::invalid;
use super::WriteContext;
use crate::aggregate::{FileRecord, TagDescriptorV1};
use crate::sync::versions::DeviceId;
use crate::vault::{seal_profile, ObjectRef, SealedProfile, UnlockedSpace};
use crate::vault_session::{
    latest_profile, project_space, Session, SessionEpoch, SessionError, SessionResult, Sessions,
};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpaceProfilePatch {
    pub name: Option<String>,
    pub icon: Option<String>,
    pub backdrop: Option<String>,
    pub cover: Option<SpaceCover>,
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SpaceCover {
    Remove,
    Existing { media_id: String },
    Upload { upload_id: String },
}

pub async fn patch_space_profile(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: SessionEpoch,
    patch: SpaceProfilePatch,
) -> SessionResult<()> {
    let open = open_write(sessions, space_id, Some(epoch)).await?;
    if let Some(backdrop) = &patch.backdrop {
        crate::commands::spaces::ordinary::validate_backdrop(backdrop).map_err(invalid)?;
    }
    let mut prepared = Prepared::empty();
    let cover = match patch.cover {
        None => None,
        Some(SpaceCover::Remove) => Some((None, Vec::new())),
        Some(SpaceCover::Existing { media_id }) => {
            let (file, refs) = existing_cover(&open.session, &media_id)?;
            Some((Some(file), refs))
        }
        Some(SpaceCover::Upload { upload_id }) => {
            let file = presealed_file(open.session.uploads.claim(&upload_id)?);
            let staged_ids = staged_object_ids(&file);
            let check = require_image(&file.record).and_then(|_| verify_hash(&file));
            if let Err(error) = check {
                discard_staged_ids(ctx.attachments(), &staged_ids);
                return Err(error);
            }
            let (record, refs, objects) =
                seal_portable(ctx.attachments(), &open.key, file)
                    .await
                    .inspect_err(|_| discard_staged_ids(ctx.attachments(), &staged_ids))?;
            prepared.objects = objects;
            Some((Some(record), refs))
        }
    };

    let result = async {
        let mut tx = ctx.pool.begin_with("BEGIN IMMEDIATE").await?;
        open.session.ensure_open()?;
        let previous = latest_profile(&mut tx, &open.key).await?;
        let mut profile = previous.clone();
        if let Some(name) = patch.name {
            profile.space.name = optional_text(name);
        }
        if let Some(icon) = patch.icon {
            profile.space.icon = optional_text(icon);
        }
        if let Some(backdrop) = patch.backdrop {
            profile.space.backdrop = Some(backdrop);
        }
        if let Some((record, refs)) = cover {
            profile.space.image = record;
            profile.object_refs = refs;
        }
        if profile == previous {
            return Ok(None);
        }
        prepare_profile(
            &open.key,
            ctx.device,
            &previous,
            &mut profile,
            &mut prepared,
        )?;
        let ids = prepared.blob_ids()?;
        store(&mut tx, &prepared).await?;
        open.session.ensure_open()?;
        tx.commit().await?;
        Ok(Some((profile, ids)))
    }
    .await;

    match result {
        Ok(Some((profile, ids))) => {
            publish_staged(ctx.attachments(), &prepared.objects)?;
            advance_profile(sessions, &open.session, &profile, ids)
        }
        Ok(None) => {
            discard_staged(ctx.attachments(), &prepared.objects);
            Ok(())
        }
        Err(error) => {
            discard_staged(ctx.attachments(), &prepared.objects);
            Err(error)
        }
    }
}

fn optional_text(value: String) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn require_image(file: &FileRecord) -> SessionResult<()> {
    if file.mime_type.starts_with("image/") {
        Ok(())
    } else {
        Err(invalid("Choose an image for the Space cover"))
    }
}

fn existing_cover(
    session: &Session,
    media_id: &str,
) -> SessionResult<(FileRecord, Vec<ObjectRef>)> {
    for memory in session.projection.list() {
        for file in &memory.aggregate.files {
            if memory
                .media_ids
                .get(&file.content_hash)
                .is_none_or(|id| id != media_id)
            {
                continue;
            }
            require_image(file)?;
            let original = memory
                .lineage
                .object_refs
                .iter()
                .find(|reference| reference.object_id.to_hex() == media_id)
                .ok_or(SessionError::NotFound("cover image"))?;
            let thumbnail = crate::vault_session::thumbnail_of(
                &memory.lineage.object_refs,
                &memory.aggregate,
                file,
            );
            return Ok((
                file.clone(),
                std::iter::once(original)
                    .chain(thumbnail)
                    .cloned()
                    .collect(),
            ));
        }
    }
    Err(SessionError::NotFound("cover image"))
}

pub(super) fn advance_profile(
    sessions: &Sessions,
    session: &Session,
    profile: &SealedProfile,
    ids: Vec<String>,
) -> SessionResult<()> {
    let mut projection = session.projection.changed(Vec::new(), &[]);
    let mut media = session.media_table().clone();
    projection.space = project_space(profile, session.space_id().to_string(), &mut media);
    projection.tags = profile.tags.clone();
    projection.seen_blobs.extend(ids);
    let media = referenced_media(&projection, media);
    sessions.advance(session.successor(projection, media))?;
    Ok(())
}

pub struct ProfileUpdate {
    pub blob: Vec<u8>,
    pub tags: Vec<TagDescriptorV1>,
    pub private_state_required: bool,
}

pub async fn profile_adding(
    conn: &mut SqliteConnection,
    key: &UnlockedSpace,
    device: &DeviceId,
    descriptors: Vec<TagDescriptorV1>,
    hand_added: Option<&str>,
) -> SessionResult<Option<ProfileUpdate>> {
    let mut profile = latest_profile(conn, key).await?;
    let previous = profile.clone();
    let mut added = false;
    if let Some(id) = hand_added {
        added |= remember_manual(&mut profile, id);
    }
    added |= merge_tags(&mut profile, descriptors);
    if !added {
        return Ok(None);
    }
    profile.space.updated_at = now_ms().max(profile.space.updated_at);
    profile.record_revision(device, Some(&previous))?;
    let blob = seal_profile(key, &profile)?;
    Ok(Some(ProfileUpdate {
        blob: blob.bytes,
        tags: profile.tags,
        private_state_required: profile.private_membership.is_some(),
    }))
}

pub(super) fn remember_manual(profile: &mut crate::vault::SealedProfile, id: &str) -> bool {
    if !profile.automatic {
        return false;
    }
    let state = profile.private_membership.get_or_insert_default();
    let added = state.manual.insert(id.to_string());
    let restored = state.restored.insert(id.to_string());
    added || restored
}

pub(super) fn remember_member(
    profile: &mut crate::vault::SealedProfile,
    aggregate: &crate::aggregate::MemoryAggregateV1,
    meaning: Option<bool>,
) {
    if !aggregate.space_removals.is_empty() {
        profile
            .private_membership
            .get_or_insert_default()
            .remember_plain_removals(aggregate);
    }
    if !profile.automatic {
        return;
    }
    if let Some(meaning) = meaning {
        if meaning {
            profile
                .private_membership
                .get_or_insert_default()
                .meaning
                .insert(aggregate.memory.id.clone());
        }
    } else {
        remember_manual(profile, &aggregate.memory.id);
    }
}

pub(super) fn merge_tags(
    profile: &mut crate::vault::SealedProfile,
    descriptors: impl IntoIterator<Item = TagDescriptorV1>,
) -> bool {
    let mut added = false;
    for tag in descriptors {
        if tag.system_behavior.is_none()
            && !profile.tags.iter().any(|held| held.tag_key == tag.tag_key)
        {
            profile.tags.push(tag);
            added = true;
        }
    }
    added
}
