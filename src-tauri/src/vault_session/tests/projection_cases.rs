use std::collections::BTreeSet;

use super::world::Fixture;
use crate::commands::spaces::protect::tests::fixture::{s, VAULT_PASSWORD};
use crate::vault_session::{card_view, detail_view, space_view, summary};

const EVERY_KIND: [&str; 8] = [
    "note", "voice", "todo", "counter", "image", "video", "file", "link",
];

#[tokio::test]
async fn unlock_projects_every_memory_kind_from_the_sealed_vault() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let listed: BTreeSet<String> = session
        .projection
        .list()
        .map(|memory| memory.aggregate.memory.kind.clone())
        .collect();
    for kind in EVERY_KIND {
        assert!(listed.contains(kind), "missing kind {kind}: {listed:?}");
    }
    for (kind, memory_id) in &fixture.seeded.kinds {
        let projected = session
            .projection
            .get(memory_id)
            .unwrap_or_else(|| panic!("{kind} memory is not in the projection"));
        assert_eq!(&projected.aggregate.memory.kind, kind);
    }
}

#[tokio::test]
async fn the_scene_chosen_before_protection_comes_back_from_the_seal() {
    let station = Fixture::sealed_with_backdrop("station").await;
    let session = station.unlock().await;
    assert_eq!(session.projection.space.backdrop.as_deref(), Some("station"));
    assert_eq!(space_view(&session).backdrop.as_deref(), Some("station"));

    let cards = Fixture::sealed().await;
    let session = cards.unlock().await;
    assert_eq!(space_view(&session).backdrop, None);
}

#[tokio::test]
async fn the_space_profile_and_summary_come_from_the_seal() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let space = &session.projection.space;
    assert_eq!(space.id, fixture.vault_space_id);
    assert_eq!(space.name.as_deref(), Some(s("space-name").as_str()));
    assert_eq!(space.slug, s("space-slug"));
    assert_eq!(space.icon.as_deref(), Some(s("space-icon").as_str()));
    let locked_key = crate::tags::tag_key(&s("locked-tag"));
    assert!(space.locked_tags.contains(&locked_key));
    let spelling = session
        .projection
        .tags
        .iter()
        .find(|tag| tag.tag_key == locked_key)
        .map(|tag| tag.tag_name.as_str());
    assert_eq!(spelling, Some(s("locked-tag").as_str()));
    assert!(space.image_media_id.is_some());

    let summary = summary(&session);
    assert_eq!(summary.space_id, fixture.vault_space_id);
    assert_eq!(summary.epoch, session.epoch.0);
    assert_eq!(summary.memory_count, session.projection.len());
}

#[tokio::test]
async fn trashed_memories_are_not_listed_and_the_list_is_newest_first() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let trashed = s("m5-trashed");
    assert!(session.projection.get(&trashed).is_none());
    let order: Vec<_> = session
        .projection
        .list()
        .map(|memory| {
            (
                memory.aggregate.memory.created_at,
                memory.aggregate.memory.id.clone(),
            )
        })
        .collect();
    let mut expected = order.clone();
    expected.sort_by(|a, b| b.cmp(a));
    assert_eq!(order, expected);
}

#[tokio::test]
async fn card_and_detail_views_carry_the_children_of_each_kind() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let todo = session
        .projection
        .get(&fixture.memory_id_of_kind("todo"))
        .unwrap();
    let todo_detail = detail_view(&session, todo);
    assert_eq!(
        todo_detail.aggregate.task_items[0].text.as_deref(),
        Some(s("task-text").as_str())
    );
    assert_eq!(
        todo_detail.aggregate.schedules[0].custom_title.as_deref(),
        Some(s("custom-title").as_str())
    );

    let counter = session
        .projection
        .get(&fixture.memory_id_of_kind("counter"))
        .unwrap();
    assert_eq!(
        detail_view(&session, counter).aggregate.counter_entries[0]
            .note
            .as_deref(),
        Some(s("counter-note").as_str())
    );

    let voice = session
        .projection
        .get(&fixture.memory_id_of_kind("voice"))
        .unwrap();
    let voice_detail = detail_view(&session, voice);
    assert_eq!(
        voice_detail
            .aggregate
            .voice
            .as_ref()
            .unwrap()
            .transcript
            .as_deref(),
        Some(s("transcript").as_str())
    );
    assert!(!voice_detail.card.attachments.is_empty());
    assert_eq!(
        voice_detail
            .card
            .voice
            .as_ref()
            .unwrap()
            .transcript
            .as_deref(),
        Some(s("transcript").as_str())
    );
    assert!(!voice_detail.card.media_unreadable);

    let todo_card = card_view(todo);
    assert_eq!(
        todo_card.task_items[0].text.as_deref(),
        Some(s("task-text").as_str())
    );
    let counter_card = card_view(counter);
    assert!(counter_card.counter.is_some());
    assert_eq!(
        counter_card.counter_entries[0].note.as_deref(),
        Some(s("counter-note").as_str())
    );

    let link = session
        .projection
        .get(&fixture.memory_id_of_kind("link"))
        .unwrap();
    assert_eq!(
        card_view(link).source_url.as_deref(),
        Some(s("link-url").as_str())
    );

    let note = session
        .projection
        .get(&fixture.memory_id_of_kind("note"))
        .unwrap();
    let note_card = card_view(note);
    assert_eq!(note_card.title.as_deref(), Some(s("title").as_str()));
    assert!(note_card.is_pinned == 1);
    assert!(note_card.attachments.len() >= 2);
}

#[tokio::test]
async fn the_space_view_lists_cards_with_media_ids_for_files() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let view = space_view(&session);
    assert_eq!(view.memories.len(), session.projection.len());
    let image = view
        .memories
        .iter()
        .find(|card| card.kind == "image")
        .unwrap();
    assert_eq!(image.attachments.len(), 1);
    assert_eq!(image.attachments[0].id.len(), 32);
    assert_eq!(image.attachments[0].mime_type, "image/png");
    assert_eq!(view.epoch, session.epoch.0);
    assert_eq!(view.unreadable_blobs, 0);
}

#[tokio::test]
async fn a_wrong_password_opens_nothing_and_installs_nothing() {
    let fixture = Fixture::sealed().await;

    assert!(fixture.unlock_by_id("not the password").await.is_err());
    let none = crate::vault_session::unlock_with_password(
        &fixture.sessions,
        &fixture.world.pool,
        "also not the password",
    )
    .await
    .unwrap();
    assert!(none.is_none());
    assert!(fixture.sessions.all().is_empty());
    assert!(fixture.unlock_by_id(VAULT_PASSWORD).await.is_ok());
    assert_eq!(fixture.sessions.all().len(), 1);
}

#[tokio::test]
async fn a_memory_whose_file_has_no_readable_media_is_marked_unreadable() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;
    let voice = session
        .projection
        .get(&fixture.memory_id_of_kind("voice"))
        .unwrap();
    assert!(!card_view(voice).media_unreadable);

    let mut without_media = voice.clone();
    without_media.media_ids.clear();
    let card = card_view(&without_media);
    assert!(card.media_unreadable);
    assert!(card.attachments.is_empty());
}
