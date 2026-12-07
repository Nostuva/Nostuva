use std::collections::BTreeMap;

use serde::Serialize;

use super::projection::{ProjectedMemory, ProjectedSpace};
use super::session::Session;
use crate::aggregate::{
    CounterEntryRecord, CounterRecord, FileRecord, MemoryAggregateV1, TagDescriptorV1,
    TaskItemRecord, VoiceRecord,
};

#[derive(Debug, Serialize)]
pub struct SessionSummary {
    pub space_id: String,
    pub slug: String,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub epoch: u64,
    pub memory_count: usize,
}

#[derive(Debug, Serialize)]
pub struct AttachmentView {
    pub id: String,
    pub thumbnail_id: Option<String>,
    pub content_hash: String,
    pub mime_type: String,
    pub byte_size: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub original_name: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Serialize)]
pub struct ColorView {
    pub hex: String,
    pub weight: f64,
}

#[derive(Debug, Serialize)]
pub struct MemoryCardView {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub description: Option<String>,
    pub source_url: Option<String>,
    pub source_kind: Option<String>,
    pub payload_json: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub is_pinned: i64,
    pub attachments: Vec<AttachmentView>,
    pub colors: Vec<ColorView>,
    pub has_conflict: bool,
    pub media_unreadable: bool,
    pub counter: Option<CounterRecord>,
    pub counter_entries: Vec<CounterEntryRecord>,
    pub voice: Option<VoiceRecord>,
    pub task_items: Vec<TaskItemRecord>,
}

#[derive(Debug, Serialize)]
pub struct SpaceView {
    pub id: String,
    pub slug: String,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub image_media_id: Option<String>,
    pub backdrop: Option<String>,
    pub locked_tags: Vec<String>,
    pub query_string: Option<String>,
    pub epoch: u64,
    pub created_at: i64,
    pub updated_at: i64,
    pub unreadable_blobs: usize,
    pub tags: Vec<TagDescriptorV1>,
    pub memories: Vec<MemoryCardView>,
    pub trashed_count: usize,
}

#[derive(Debug, Serialize)]
pub struct TrashedMemoryView {
    pub card: MemoryCardView,
    pub deleted_at: i64,
}

#[derive(Debug, Serialize)]
pub struct SearchHitView {
    pub memory: MemoryCardView,
    pub score: f32,
}

#[derive(Debug, Serialize)]
pub struct MemoryDetailView {
    pub card: MemoryCardView,
    pub aggregate: MemoryAggregateV1,
    pub tag_names: BTreeMap<String, String>,
    pub space_epoch: u64,
    pub head_ids: Vec<String>,
}

pub fn summary(session: &Session) -> SessionSummary {
    let space = &session.projection.space;
    SessionSummary {
        space_id: space.id.clone(),
        slug: space.slug.clone(),
        name: space.name.clone(),
        icon: space.icon.clone(),
        epoch: session.epoch.0,
        memory_count: session.projection.len(),
    }
}

pub fn space_view(session: &Session) -> SpaceView {
    let ProjectedSpace {
        id,
        automatic: _,
        slug,
        name,
        icon,
        image_media_id,
        backdrop,
        locked_tags,
        created_at,
        updated_at,
    } = session.projection.space.clone();
    SpaceView {
        id,
        slug,
        name,
        icon,
        image_media_id,
        backdrop,
        locked_tags,
        query_string: None,
        epoch: session.epoch.0,
        created_at,
        updated_at,
        unreadable_blobs: session.projection.unreadable_blobs,
        tags: session.projection.tags.clone(),
        memories: session.projection.list().map(card_view).collect(),
        trashed_count: session.projection.trashed_len(),
    }
}

pub fn trashed_views(session: &Session) -> Vec<TrashedMemoryView> {
    session
        .projection
        .trashed()
        .filter_map(|projected| {
            Some(TrashedMemoryView {
                card: card_view(projected),
                deleted_at: projected.aggregate.memory.deleted_at?,
            })
        })
        .collect()
}

pub fn card_view(projected: &ProjectedMemory) -> MemoryCardView {
    let aggregate = &projected.aggregate;
    let memory = &aggregate.memory;
    let attachments = attachment_views(projected);
    MemoryCardView {
        id: memory.id.clone(),
        kind: memory.kind.clone(),
        title: memory.title.clone(),
        body: memory.body.clone(),
        description: memory.description.clone(),
        source_url: memory.source_url.clone(),
        source_kind: memory.source_kind.clone(),
        payload_json: memory.payload_json.clone(),
        created_at: memory.created_at,
        updated_at: memory.updated_at,
        is_pinned: memory.is_pinned as i64,
        media_unreadable: attachments.len() < aggregate.attachments.len(),
        attachments,
        colors: color_views(aggregate),
        has_conflict: projected.conflicted,
        counter: aggregate.counter.clone(),
        counter_entries: aggregate.counter_entries.clone(),
        voice: aggregate.voice.clone(),
        task_items: live_task_items(aggregate),
    }
}

pub fn detail_view(session: &Session, projected: &ProjectedMemory) -> MemoryDetailView {
    MemoryDetailView {
        card: card_view(projected),
        aggregate: projected.aggregate.clone(),
        tag_names: tag_names_of(session, projected),
        space_epoch: session.epoch.0,
        head_ids: projected
            .lineage
            .versions
            .iter()
            .map(|(id, _)| id.clone())
            .collect(),
    }
}

fn live_task_items(aggregate: &MemoryAggregateV1) -> Vec<TaskItemRecord> {
    let mut items: Vec<TaskItemRecord> = aggregate
        .task_items
        .iter()
        .filter(|item| item.deleted_at.is_none())
        .cloned()
        .collect();
    items.sort_by_key(|item| item.position);
    items
}

fn tag_names_of(session: &Session, projected: &ProjectedMemory) -> BTreeMap<String, String> {
    projected
        .aggregate
        .tags
        .iter()
        .map(|tag| {
            let spelling = session
                .projection
                .tags
                .iter()
                .find(|descriptor| descriptor.tag_key == tag.tag_key)
                .map_or(&tag.tag_key, |descriptor| &descriptor.tag_name);
            (tag.tag_key.clone(), spelling.clone())
        })
        .collect()
}

fn attachment_views(projected: &ProjectedMemory) -> Vec<AttachmentView> {
    let aggregate = &projected.aggregate;
    let mut links: Vec<_> = aggregate.attachments.iter().collect();
    links.sort_by_key(|link| (link.position.unwrap_or(i64::MAX), link.created_at));
    links
        .into_iter()
        .filter_map(|link| {
            let file = file_of(aggregate, &link.content_hash)?;
            let media_id = projected.media_ids.get(&file.content_hash)?;
            Some(AttachmentView {
                id: media_id.clone(),
                thumbnail_id: projected.thumbnail_ids.get(&file.content_hash).cloned(),
                content_hash: file.content_hash.clone(),
                mime_type: file.mime_type.clone(),
                byte_size: file.byte_size,
                width: file.width,
                height: file.height,
                original_name: file.original_name.clone(),
                created_at: file.created_at,
            })
        })
        .collect()
}

fn file_of<'a>(aggregate: &'a MemoryAggregateV1, content_hash: &str) -> Option<&'a FileRecord> {
    aggregate
        .files
        .iter()
        .find(|file| file.content_hash == content_hash)
}

fn color_views(aggregate: &MemoryAggregateV1) -> Vec<ColorView> {
    let mut colors: Vec<ColorView> = aggregate
        .signals
        .iter()
        .flat_map(|signal| &signal.colors)
        .filter_map(|color| {
            Some(ColorView {
                hex: color.hex_color.clone()?,
                weight: color.weight,
            })
        })
        .collect();
    colors.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    colors
}
