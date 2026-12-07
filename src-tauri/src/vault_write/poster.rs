use std::sync::Arc;

use zeroize::Zeroizing;

use super::context::WriteContext;
use super::files::{discard_staged_ids, seal_thumbnail};
use super::save::{open_write, write_and_advance, Change};
use super::seal::{invalid, seal_aggregate, SealedVersion};
use crate::aggregate::{FileRecord, FileThumbnailRecord, Package};
use crate::commands::thumbnails::jpeg_dimensions;
use crate::vault::{ObjectRole, UnlockedSpace};
use crate::vault_session::{ProjectedMemory, SessionEpoch, SessionError, SessionResult, Sessions};

const POSTER_MIME: &str = "image/jpeg";

pub struct PosterOutcome {
    pub thumbnail_id: String,
    pub stored: bool,
}

fn poster_marker() -> FileThumbnailRecord {
    FileThumbnailRecord {
        mime_type: POSTER_MIME.to_string(),
        byte_size: 0,
        width: None,
        height: None,
    }
}

fn takes_poster(mime_type: &str) -> bool {
    mime_type == "application/pdf" || mime_type.starts_with("video/")
}

pub async fn attach_poster(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_id: &str,
    content_hash: &str,
    jpeg: Zeroizing<Vec<u8>>,
) -> SessionResult<PosterOutcome> {
    jpeg_dimensions(&jpeg).map_err(SessionError::Invalid)?;
    let open = open_write(sessions, space_id, epoch).await?;
    let existing = open
        .session
        .projection
        .get(memory_id)
        .ok_or(SessionError::NotFound("memory"))?;
    let file = file_needing_poster(existing, content_hash)?;
    if let (Some(thumbnail_id), Some(_)) =
        (existing.thumbnail_ids.get(content_hash), &file.thumbnail)
    {
        return Ok(PosterOutcome {
            thumbnail_id: thumbnail_id.clone(),
            stored: false,
        });
    }
    let sealed = seal_with_poster(ctx, &open.key, existing, content_hash, jpeg).await?;
    let thumbnail_id = sealed
        .projected
        .thumbnail_ids
        .get(content_hash)
        .cloned()
        .ok_or_else(|| invalid("the sealed poster was not linked to its file"))?;
    let SealedVersion {
        prepared,
        projected,
        media,
    } = sealed;
    write_and_advance(ctx, sessions, &open.session, prepared, |table| {
        table.extend(media);
        Change::memories(vec![projected], Vec::new())
    })
    .await?;
    Ok(PosterOutcome {
        thumbnail_id,
        stored: true,
    })
}

fn file_needing_poster<'a>(
    existing: &'a ProjectedMemory,
    content_hash: &str,
) -> SessionResult<&'a FileRecord> {
    if existing.conflicted {
        return Err(invalid("resolve the conflict before adding a poster"));
    }
    let file = existing
        .aggregate
        .files
        .iter()
        .find(|file| file.content_hash == content_hash)
        .ok_or(SessionError::NotFound("file"))?;
    if !takes_poster(&file.mime_type) {
        return Err(invalid(format!("no poster for {}", file.mime_type)));
    }
    Ok(file)
}

pub(super) async fn seal_with_poster(
    ctx: &WriteContext<'_>,
    key: &Arc<UnlockedSpace>,
    existing: &ProjectedMemory,
    content_hash: &str,
    jpeg: Zeroizing<Vec<u8>>,
) -> SessionResult<SealedVersion> {
    let lineage = &existing.lineage;
    let mut aggregate = existing.aggregate.clone();
    if let Some(file) = aggregate
        .files
        .iter_mut()
        .find(|file| file.content_hash == content_hash)
    {
        file.thumbnail = Some(poster_marker());
    }
    aggregate.validate()?;
    let (reference, object) = seal_thumbnail(ctx.attachments(), key, content_hash, jpeg).await?;
    let staged_id = reference.object_id.to_hex();
    let mut references = lineage.object_refs.clone();
    references
        .retain(|held| !(held.role == ObjectRole::Thumbnail && held.content_hash == content_hash));
    references.push(reference);
    seal_aggregate(ctx, key, aggregate, references, vec![object], Some(lineage)).inspect_err(|_| {
        discard_staged_ids(ctx.attachments(), &[staged_id]);
    })
}
