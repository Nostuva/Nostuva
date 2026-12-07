use std::collections::BTreeSet;
use std::sync::Arc;

use crate::aggregate::{AttachmentRecord, MemoryAggregateV1, SignalRecord, TagOrigin, TagRecord};
use crate::links::capture::{CaptureCancellation, CaptureRequest, CaptureTarget};
use crate::links::model::LinkDetails;
use crate::vault_session::{
    ProjectedMemory, Session, SessionEpoch, SessionError, SessionResult, Sessions,
};

use super::commit::discard_staged;
use super::save::{editable_draft, open_write, write_and_advance_checked, Change, WriteGuard};
use super::seal::{invalid, seal_version};
use super::{MemoryDraft, PortableFile, WriteContext};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkCaptureContent {
    Details,
    Screenshots,
}

pub(crate) struct LinkCaptureReplacement {
    pub content: LinkCaptureContent,
    pub details: LinkDetails,
    pub files: Vec<PortableFile>,
    pub signals: Vec<SignalRecord>,
    pub automatic_tags: Vec<TagRecord>,
    pub analysis_baseline: Option<String>,
}

pub(crate) async fn apply_link_capture(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    request: &CaptureRequest,
    expected: &LinkDetails,
    replacement: LinkCaptureReplacement,
    cancellation: &CaptureCancellation,
) -> SessionResult<Option<Arc<Session>>> {
    apply_link_capture_guarded(
        ctx,
        sessions,
        request,
        expected,
        replacement,
        cancellation,
        || Ok(()),
    )
    .await
}

pub(crate) async fn apply_link_capture_guarded(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    request: &CaptureRequest,
    expected: &LinkDetails,
    replacement: LinkCaptureReplacement,
    cancellation: &CaptureCancellation,
    check: impl Fn() -> SessionResult<()> + Send + Sync,
) -> SessionResult<Option<Arc<Session>>> {
    let CaptureTarget::Protected {
        space_id,
        memory_id,
        session_epoch,
    } = &request.target
    else {
        return Err(invalid("Protected capture requires a protected target"));
    };
    let epoch = SessionEpoch(*session_epoch);
    let guard = CaptureGuard {
        sessions,
        space_id,
        epoch,
        cancellation,
        check,
    };
    guard.check_memory()?;
    let open = open_write(sessions, space_id, Some(epoch)).await?;
    let existing = open
        .session
        .projection
        .get(memory_id)
        .ok_or(SessionError::NotFound("memory"))?;
    let draft = replacement_draft(existing, &request.url, expected, replacement)?;
    let prepared = editable_draft(space_id, &open.session, Some(existing), draft)?;
    let sealed = seal_version(ctx, &open.key, prepared, Some(&existing.lineage)).await?;
    if let Err(error) = guard.check_memory() {
        discard_staged(ctx.attachments(), &sealed.prepared.objects);
        return Err(error);
    }
    write_and_advance_checked(
        ctx,
        sessions,
        &open.session,
        sealed.prepared,
        |media| {
            media.extend(sealed.media);
            Change::memories(vec![sealed.projected], Vec::new())
        },
        guard,
    )
    .await
}

struct CaptureGuard<'a, F> {
    sessions: &'a Sessions,
    space_id: &'a str,
    epoch: SessionEpoch,
    cancellation: &'a CaptureCancellation,
    check: F,
}

impl<F: Fn() -> SessionResult<()> + Send + Sync> CaptureGuard<'_, F> {
    fn check_memory(&self) -> SessionResult<()> {
        if self.cancellation.is_cancelled() {
            return Err(SessionError::Stale);
        }
        self.sessions
            .get(self.space_id, Some(self.epoch))?
            .ensure_open()?;
        (self.check)()
    }
}

#[async_trait::async_trait]
impl<F: Fn() -> SessionResult<()> + Send + Sync> WriteGuard for CaptureGuard<'_, F> {
    async fn check(&self, conn: &mut sqlx::SqliteConnection) -> SessionResult<()> {
        self.check_memory()?;
        if !crate::links::settings::enabled_on(conn).await? {
            return Err(SessionError::Stale);
        }
        self.check_memory()
    }
}

pub(super) fn replacement_draft(
    existing: &ProjectedMemory,
    expected_url: &str,
    expected: &LinkDetails,
    mut replacement: LinkCaptureReplacement,
) -> SessionResult<MemoryDraft> {
    let memory = &existing.aggregate.memory;
    if existing.conflicted {
        return Err(invalid("Resolve the conflict before capturing the link"));
    }
    if memory.kind != "link"
        || memory.deleted_at.is_some()
        || memory.source_url.as_deref() != Some(expected_url)
    {
        return Err(invalid(
            "The protected link changed before capture completed",
        ));
    }
    let current = stored_details(memory)?;
    if !same_capture_fields(&current, expected) {
        return Err(invalid(
            "Newer link details arrived; capture again to replace them",
        ));
    }
    crate::links::validation::page_url(expected_url).map_err(invalid)?;
    crate::links::validation::details(&replacement.details).map_err(invalid)?;
    if replacement.content == LinkCaptureContent::Details {
        if !replacement.details.screenshots.is_empty() || replacement.details.captured_at.is_some()
        {
            return Err(invalid("Page details cannot replace screenshots"));
        }
        replacement.details.screenshots = current.screenshots.clone();
        replacement.details.captured_at = current.captured_at;
    }
    let referenced = hashes(&replacement.details);
    for file in &replacement.files {
        if !referenced.contains(file.record.content_hash.as_str()) {
            return Err(invalid(
                "Captured file is not referenced by the protected link",
            ));
        }
        super::files::verify_hash(file)?;
    }
    let known: BTreeSet<_> = existing
        .aggregate
        .files
        .iter()
        .map(|file| file.content_hash.as_str())
        .collect();
    let mut incoming = BTreeSet::new();
    replacement.files.retain(|file| {
        !known.contains(file.record.content_hash.as_str())
            && incoming.insert(file.record.content_hash.clone())
    });
    let mut details = replacement.details;
    let original_title = details.extra.remove("originalTitle");
    details.extra = current.extra.clone();
    match original_title {
        Some(title) => {
            details.extra.insert("originalTitle".into(), title);
        }
        None => {
            details.extra.remove("originalTitle");
        }
    }
    let mut aggregate = existing.aggregate.clone();
    replace_files(
        &mut aggregate,
        existing,
        &current,
        &details,
        &replacement.files,
    )?;
    if replacement
        .analysis_baseline
        .as_ref()
        .is_some_and(|expected| *expected != link_analysis_fingerprint(&aggregate))
    {
        replacement.signals.clear();
        replacement.automatic_tags.clear();
    }
    replace_analysis(
        &mut aggregate,
        replacement.signals,
        replacement.automatic_tags,
        replacement.content,
    )?;
    aggregate.memory.payload_json = Some(
        serde_json::to_string(&details)
            .map_err(|_| invalid("Could not encode protected link details"))?,
    );
    Ok(MemoryDraft {
        aggregate,
        new_files: replacement.files,
        tag_spellings: Vec::new(),
    })
}

fn stored_details(memory: &crate::aggregate::MemoryRecord) -> SessionResult<LinkDetails> {
    Ok(memory
        .payload_json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| invalid("Invalid protected link details"))?
        .unwrap_or_default())
}

pub(super) fn forget_details_of_an_old_address(
    existing: &ProjectedMemory,
    aggregate: &mut MemoryAggregateV1,
) -> SessionResult<()> {
    let before = &existing.aggregate.memory;
    if before.kind != "link" || aggregate.memory.source_url == before.source_url {
        return Ok(());
    }
    let empty = LinkDetails::default();
    let previous = stored_details(before).unwrap_or_default();
    replace_files(aggregate, existing, &previous, &empty, &[])?;
    aggregate.memory.payload_json = Some(
        serde_json::to_string(&empty)
            .map_err(|_| invalid("Could not encode protected link details"))?,
    );
    Ok(())
}

fn same_capture_fields(left: &LinkDetails, right: &LinkDetails) -> bool {
    fn comparable(details: &LinkDetails) -> LinkDetails {
        let mut details = details.clone();
        details.extra.retain(|key, _| key == "originalTitle");
        details
    }
    comparable(left) == comparable(right)
}

fn hashes(details: &LinkDetails) -> BTreeSet<&str> {
    details
        .main_image
        .iter()
        .chain(details.icon.iter())
        .map(|image| image.content_hash.as_str())
        .chain(
            details
                .screenshots
                .iter()
                .map(|image| image.content_hash.as_str()),
        )
        .collect()
}

fn replace_files(
    aggregate: &mut MemoryAggregateV1,
    existing: &ProjectedMemory,
    old: &LinkDetails,
    new: &LinkDetails,
    files: &[PortableFile],
) -> SessionResult<()> {
    let wanted = hashes(new);
    let old = hashes(old);
    let removed = old
        .difference(&wanted)
        .copied()
        .filter(|hash| {
            !aggregate.memory.body.as_deref().is_some_and(|body| {
                body.contains(*hash)
                    || existing
                        .media_ids
                        .get(*hash)
                        .is_some_and(|id| body.contains(id))
            })
        })
        .collect::<BTreeSet<_>>();
    aggregate
        .files
        .retain(|file| !removed.contains(file.content_hash.as_str()));
    aggregate
        .attachments
        .retain(|file| !removed.contains(file.content_hash.as_str()));
    for file in files {
        aggregate
            .files
            .retain(|previous| previous.content_hash != file.record.content_hash);
        aggregate.files.push(file.record.clone());
    }
    let mut positions: BTreeSet<_> = aggregate
        .attachments
        .iter()
        .filter_map(|file| file.position)
        .collect();
    let mut position = 0i64;
    for hash in ordered_hashes(new) {
        if !aggregate.files.iter().any(|file| file.content_hash == hash) {
            return Err(invalid(
                "Protected link references a file that is not available",
            ));
        }
        if aggregate
            .attachments
            .iter()
            .any(|attachment| attachment.content_hash == hash)
        {
            continue;
        }
        while positions.contains(&position) {
            position = position
                .checked_add(1)
                .ok_or_else(|| invalid("Attachment positions are exhausted"))?;
        }
        aggregate.attachments.push(AttachmentRecord {
            content_hash: hash.to_string(),
            position: Some(position),
            created_at: super::now_ms(),
        });
        positions.insert(position);
    }
    Ok(())
}

fn ordered_hashes(details: &LinkDetails) -> Vec<&str> {
    let mut result = Vec::new();
    for image in &details.main_image {
        result.push(image.content_hash.as_str());
    }
    for role in crate::links::model::ScreenshotRole::ALL {
        if let Some(image) = details.screenshots.iter().find(|image| image.role == role) {
            result.push(&image.content_hash);
        }
    }
    for image in &details.icon {
        result.push(image.content_hash.as_str());
    }
    result
}

fn replace_analysis(
    aggregate: &mut MemoryAggregateV1,
    signals: Vec<SignalRecord>,
    tags: Vec<TagRecord>,
    content: LinkCaptureContent,
) -> SessionResult<()> {
    if signals.iter().any(|signal| !capture_signal(signal)) {
        return Err(invalid("Unexpected signal in protected capture output"));
    }
    if tags.iter().any(|tag| {
        tag.added_by != TagOrigin::Auto
            || tag.source.as_deref() != Some(crate::media::tags::TAG_SOURCE)
    }) {
        return Err(invalid("Unexpected tag source in protected capture output"));
    }
    if content == LinkCaptureContent::Details && signals.is_empty() && tags.is_empty() {
        return Ok(());
    }
    if content == LinkCaptureContent::Details
        && signals
            .iter()
            .any(|signal| signal.signal_type != "tag_synthesis")
    {
        return Err(invalid("Page details cannot replace screenshot analysis"));
    }
    aggregate.signals.retain(|signal| {
        !capture_signal(signal)
            || content == LinkCaptureContent::Details && signal.signal_type == "ocr"
    });
    aggregate.signals.extend(signals);
    aggregate.tags.retain(|tag| {
        tag.added_by != TagOrigin::Auto
            || tag.source.as_deref() != Some(crate::media::tags::TAG_SOURCE)
    });
    for tag in tags {
        if aggregate
            .removed_tags
            .iter()
            .any(|removed| removed.tag_key == tag.tag_key)
        {
            continue;
        }
        if !aggregate
            .tags
            .iter()
            .any(|existing| existing.tag_key == tag.tag_key)
        {
            aggregate.tags.push(tag);
        }
    }
    let accepted: BTreeSet<_> = aggregate
        .tags
        .iter()
        .filter(|tag| {
            tag.added_by == TagOrigin::Auto
                && tag.source.as_deref() == Some(crate::media::tags::TAG_SOURCE)
        })
        .map(|tag| tag.tag_key.clone())
        .collect();
    for signal in aggregate
        .signals
        .iter_mut()
        .filter(|signal| signal.signal_type == "tag_synthesis" && capture_signal(signal))
    {
        let mut data: serde_json::Value = serde_json::from_str(&signal.data_json)
            .map_err(|_| invalid("Invalid capture tag signal"))?;
        if let Some(tags) = data
            .get_mut("tags")
            .and_then(serde_json::Value::as_array_mut)
        {
            tags.retain(|tag| {
                tag.get("name")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|name| accepted.contains(&crate::tags::tag_key(name)))
            });
        }
        signal.data_json =
            serde_json::to_string(&data).map_err(|_| invalid("Could not encode capture tags"))?;
    }
    Ok(())
}

fn capture_signal(signal: &SignalRecord) -> bool {
    signal.producer.starts_with("local:link:ocr:")
        || signal.producer
            == format!(
                "{}:link:text",
                crate::media::embeddings::EMBEDDING_MODEL_KEY
            )
        || signal.producer
            == format!(
                "{}:link:image",
                crate::media::embeddings::EMBEDDING_MODEL_KEY
            )
        || signal.signal_type == "tag_synthesis"
            && signal.producer == crate::media::embeddings::EMBEDDING_MODEL_KEY
}

pub(crate) fn link_analysis_fingerprint(aggregate: &MemoryAggregateV1) -> String {
    use sha2::{Digest, Sha256};
    let readings: Vec<_> = aggregate
        .signals
        .iter()
        .filter(|signal| matches!(signal.signal_type.as_str(), "ocr" | "caption"))
        .map(|signal| (&signal.id, &signal.data_json))
        .collect();
    let bytes = serde_json::to_vec(&(
        &aggregate.memory.title,
        &aggregate.memory.description,
        &aggregate.memory.body,
        readings,
    ))
    .unwrap_or_default();
    hex::encode(Sha256::digest(bytes))
}
