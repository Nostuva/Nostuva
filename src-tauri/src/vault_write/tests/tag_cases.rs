use super::lab::{blank, memory_in, Lab};
use crate::aggregate::TagRecord;
use crate::vault_write::{create_memory, save_memory, MemoryDraft};

fn tagged(names: &[&str]) -> crate::aggregate::MemoryAggregateV1 {
    let mut aggregate = blank("note");
    aggregate.tags = names
        .iter()
        .map(|name| TagRecord::user(crate::tags::tag_key(name)))
        .collect();
    aggregate
}

fn spelling_in(session: &crate::vault_session::Session, key: &str) -> Option<String> {
    session
        .projection
        .tags
        .iter()
        .find(|tag| tag.tag_key == key)
        .map(|tag| tag.tag_name.clone())
}

#[tokio::test]
async fn a_protected_memory_keeps_the_spelling_the_user_typed_in_the_space_profile() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;

    let outcome = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate: tagged(&["iOS", "Future"]),
            new_files: Vec::new(),
            tag_spellings: vec!["iOS".to_string(), "Future".to_string()],
        },
    )
    .await
    .unwrap();

    let current = outcome.session.unwrap();
    assert_eq!(spelling_in(&current, "ios").as_deref(), Some("iOS"));
    assert_eq!(spelling_in(&current, "future").as_deref(), Some("Future"));
    let memory_id = &outcome.memory_ids[0];
    let stored = memory_in(&current, memory_id);
    assert_eq!(
        stored
            .tags
            .iter()
            .map(|tag| tag.tag_key.as_str())
            .collect::<Vec<_>>(),
        vec!["future", "ios"]
    );

    let reopened = lab.reopened().await;
    assert_eq!(spelling_in(&reopened, "ios").as_deref(), Some("iOS"));
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
}

#[tokio::test]
async fn another_casing_typed_later_does_not_change_the_spelling_of_a_known_tag() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let created = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate: tagged(&["Future"]),
            new_files: Vec::new(),
            tag_spellings: vec!["Future".to_string()],
        },
    )
    .await
    .unwrap();
    let current = created.session.unwrap();
    let blobs_before = lab.blob_count().await;
    let mut aggregate = memory_in(&current, &created.memory_ids[0]);
    aggregate.memory.title = Some("edited".to_string());

    let saved = save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(current.epoch),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: vec!["FUTURE".to_string()],
        },
    )
    .await
    .unwrap();

    assert_eq!(lab.blob_count().await, blobs_before + 1);
    let after = saved.session.unwrap();
    assert_eq!(spelling_in(&after, "future").as_deref(), Some("Future"));
}
