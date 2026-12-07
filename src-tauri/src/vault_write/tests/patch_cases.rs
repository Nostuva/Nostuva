use super::lab::{file_of, memory_in, Lab};
use crate::aggregate::{CounterEntryRecord, TaskState};
use crate::commands::spaces::protect::tests::fixture::s;
use crate::tags::tag_key;
use crate::vault_write::{attach_poster, patch_memory, MemoryPatch, TagEdit, TagPlacement};

fn note_body(text: &str, task: &str) -> String {
    serde_json::json!({
        "type": "doc",
        "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": text }] },
            { "type": "taskList", "content": [{
                "type": "taskItem",
                "attrs": { "id": "task-one", "state": "pending" },
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": task }] }]
            }]}
        ]
    })
    .to_string()
}

#[tokio::test]
async fn a_patch_seals_title_body_tags_and_tasks_without_plain_writes() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let blobs_before = lab.blob_count().await;
    let plain_before = (
        lab.world.count("SELECT COUNT(*) FROM memories").await,
        lab.world.count("SELECT COUNT(*) FROM memories_fts").await,
        lab.world.count("SELECT COUNT(*) FROM memory_task_items").await,
        lab.world.count("SELECT COUNT(*) FROM tag_meta").await,
    );

    patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &id,
        MemoryPatch {
            title: Some(Some(s("patched-title"))),
            body: Some(Some(note_body(&s("patched-body"), &s("patched-task")))),
            is_pinned: Some(true),
            tags: Some(TagEdit {
                add: vec![s("Patched Tag")],
                ..TagEdit::default()
            }),
            ..MemoryPatch::default()
        },
        Vec::new(),
        None,
    )
    .await
    .unwrap();

    assert_eq!(lab.blob_count().await, blobs_before + 2);
    assert_eq!(
        (
            lab.world.count("SELECT COUNT(*) FROM memories").await,
            lab.world.count("SELECT COUNT(*) FROM memories_fts").await,
            lab.world.count("SELECT COUNT(*) FROM memory_task_items").await,
            lab.world.count("SELECT COUNT(*) FROM tag_meta").await,
        ),
        plain_before
    );
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new(), "unlocked");

    let reopened = lab.reopened().await;
    let memory = memory_in(&reopened, &id);
    assert_eq!(memory.memory.title.as_deref(), Some(s("patched-title").as_str()));
    assert!(memory.memory.is_pinned);
    let task = memory
        .task_items
        .iter()
        .find(|task| task.id == "task-one")
        .unwrap();
    assert_eq!(task.text.as_deref(), Some(s("patched-task").as_str()));
    assert_eq!(task.state, TaskState::Pending);
    let added = tag_key(&s("Patched Tag"));
    assert!(memory.tags.iter().any(|tag| tag.tag_key == added));
    assert!(reopened
        .projection
        .tags
        .iter()
        .any(|tag| tag.tag_key == added && tag.tag_name == s("Patched Tag")));
    lab.sessions.release_all();
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new(), "relocked");
}

#[tokio::test]
async fn an_unchanged_patch_seals_nothing() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let title = memory_in(&session, &id).memory.title;
    let blobs_before = lab.blob_count().await;

    let outcome = patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &id,
        MemoryPatch {
            title: Some(title),
            ..MemoryPatch::default()
        },
        Vec::new(),
        None,
    )
    .await
    .unwrap();

    assert!(outcome.session.is_none());
    assert_eq!(lab.blob_count().await, blobs_before);
}

#[tokio::test]
async fn a_patch_keeps_a_poster_written_after_the_page_loaded() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("video");
    let video_hash = memory_in(&session, &id).files[0].content_hash.clone();
    attach_poster(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &id,
        &video_hash,
        zeroize::Zeroizing::new(tiny_jpeg()),
    )
    .await
    .unwrap();

    patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &id,
        MemoryPatch {
            title: Some(Some(s("after-poster"))),
            ..MemoryPatch::default()
        },
        Vec::new(),
        None,
    )
    .await
    .unwrap();

    let current = lab.current();
    let projected = current.projection.get(&id).unwrap();
    assert!(projected.aggregate.files[0].thumbnail.is_some());
    assert!(projected.thumbnail_ids.contains_key(&video_hash));
}

#[tokio::test]
async fn removing_a_tag_records_its_removal_and_adding_it_back_clears_it() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let name = s("Coming And Going");
    for edit in [
        TagEdit {
            add: vec![name.clone()],
            ..TagEdit::default()
        },
        TagEdit {
            remove: vec![name.clone()],
            ..TagEdit::default()
        },
    ] {
        patch_memory(
            &lab.ctx(),
            &lab.sessions,
            &lab.vault_id,
            None,
            &id,
            MemoryPatch {
                tags: Some(edit),
                ..MemoryPatch::default()
            },
            Vec::new(),
            None,
        )
        .await
        .unwrap();
    }
    let key = tag_key(&name);
    let removed = memory_in(&lab.current(), &id);
    assert!(!removed.tags.iter().any(|tag| tag.tag_key == key));
    assert!(removed.removed_tags.iter().any(|gone| gone.tag_key == key));

    patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(lab.current().epoch),
        &id,
        MemoryPatch {
            tags: Some(TagEdit {
                add: vec![name],
                ..TagEdit::default()
            }),
            ..MemoryPatch::default()
        },
        Vec::new(),
        None,
    )
    .await
    .unwrap();
    let back = memory_in(&lab.current(), &id);
    assert!(back.tags.iter().any(|tag| tag.tag_key == key));
    assert!(!back.removed_tags.iter().any(|gone| gone.tag_key == key));
    let _ = session;
}

#[tokio::test]
async fn counter_fields_are_sealed_on_a_counter_and_refused_elsewhere() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let counter_id = lab.memory_id("counter");
    let mut counter = memory_in(&session, &counter_id).counter.unwrap();
    counter.total_count = 41;
    let entries = vec![CounterEntryRecord {
        id: String::new(),
        entry_date: "2026-11-02".to_string(),
        increment_count: 2,
        note: Some(s("day-note")),
        created_at: 1,
        updated_at: 1,
    }];

    patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &counter_id,
        MemoryPatch {
            counter: Some(counter.clone()),
            counter_entries: Some(entries.clone()),
            ..MemoryPatch::default()
        },
        Vec::new(),
        None,
    )
    .await
    .unwrap();
    let sealed = memory_in(&lab.current(), &counter_id);
    assert_eq!(sealed.counter.unwrap().total_count, 41);
    assert_eq!(sealed.counter_entries.len(), 1);
    assert!(!sealed.counter_entries[0].id.is_empty());

    let refused = patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &lab.memory_id("note"),
        MemoryPatch {
            counter: Some(counter),
            ..MemoryPatch::default()
        },
        Vec::new(),
        None,
    )
    .await;
    assert!(refused.is_err());
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
}

#[tokio::test]
async fn a_patch_with_a_new_file_seals_it_beside_the_text() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let file = file_of("pasted-into-note", "image/png");
    let hash = file.record.content_hash.clone();

    patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &id,
        MemoryPatch::default(),
        vec![file],
        None,
    )
    .await
    .unwrap();

    let current = lab.current();
    let projected = current.projection.get(&id).unwrap();
    assert!(projected.aggregate.files.iter().any(|f| f.content_hash == hash));
    assert!(projected.media_ids.contains_key(&hash));
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
}

fn tiny_jpeg() -> Vec<u8> {
    let image = image::RgbImage::from_pixel(4, 4, image::Rgb([10, 20, 30]));
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

#[tokio::test]
async fn a_patch_made_against_older_heads_is_refused() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let seen = session.projection.get(&id).unwrap().lineage.versions[0].0.clone();
    patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &id,
        MemoryPatch {
            title: Some(Some(s("newer elsewhere"))),
            ..MemoryPatch::default()
        },
        Vec::new(),
        Some(vec![seen.clone()]),
    )
    .await
    .unwrap();
    let blobs = lab.blob_count().await;

    let stale = patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &id,
        MemoryPatch {
            title: Some(Some(s("held while locked"))),
            ..MemoryPatch::default()
        },
        Vec::new(),
        Some(vec![seen]),
    )
    .await;

    assert!(stale.is_err());
    assert_eq!(lab.blob_count().await, blobs);
    assert_eq!(
        memory_in(&lab.current(), &id).memory.title.as_deref(),
        Some(s("newer elsewhere").as_str())
    );
}

#[tokio::test]
async fn row_tags_stay_when_their_chips_go_and_chips_alone_never_make_a_row_tag() {
    let lab = Lab::protected().await;
    let _session = lab.unlock().await;
    let id = lab.memory_id("note");
    let edit = |add: &[&str], remove: &[&str], placement| TagEdit {
        add: add.iter().map(|name| s(name)).collect(),
        remove: remove.iter().map(|name| s(name)).collect(),
        placement,
    };
    for tags in [
        edit(&["harbour"], &[], TagPlacement::Row),
        edit(&["harbour", "sketch"], &[], TagPlacement::Chip),
        edit(&[], &["harbour", "sketch"], TagPlacement::Chip),
    ] {
        patch_memory(
            &lab.ctx(),
            &lab.sessions,
            &lab.vault_id,
            None,
            &id,
            MemoryPatch {
                tags: Some(tags),
                ..MemoryPatch::default()
            },
            Vec::new(),
            None,
        )
        .await
        .unwrap();
    }
    let kept = memory_in(&lab.current(), &id);
    let state_of = |name: &str| {
        let key = tag_key(&s(name));
        kept.tags.iter().find(|tag| tag.tag_key == key).map(|tag| tag.explicit)
    };
    assert_eq!(state_of("harbour"), Some(true));
    assert_eq!(state_of("sketch"), None);
    assert_eq!(
        crate::vault_write::explicit_among(&kept, &[s("harbour"), s("sketch")]),
        vec![s("harbour")]
    );
}
