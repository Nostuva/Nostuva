use super::{
    engine,
    query::{SavedQuery, SpaceQuery},
};
use crate::commands::spaces::automatic::{hand_edit, save, update, HandEdit};
use crate::search::blocks::{Block, HasName, TypeName};
use crate::search::memory_search::{search_memories, SemanticQuery};
use crate::testing::*;
use chrono::{TimeZone, Utc};
use sqlx::SqlitePool;

fn query(blocks: Vec<Block>) -> SpaceQuery {
    SpaceQuery {
        blocks,
        ..SpaceQuery::default()
    }
    .pin(&Utc.with_ymd_and_hms(2026, 11, 14, 12, 0, 0).unwrap())
    .unwrap()
}

async fn automatic(pool: &SqlitePool, blocks: Vec<Block>) -> String {
    let (id, _) = save(pool, Some("Collected".into()), query(blocks))
        .await
        .unwrap();
    engine::recompute_space(pool, &id, None).await.unwrap();
    id
}

async fn drain(pool: &SqlitePool) -> usize {
    let spaces: Vec<(String, String)> =
        sqlx::query_as("SELECT id, query_string FROM spaces WHERE is_automatic")
            .fetch_all(pool)
            .await
            .unwrap();
    let spaces: Vec<_> = spaces
        .into_iter()
        .map(|(id, text)| (id, text, None))
        .collect();
    let ids: Vec<String> = sqlx::query_scalar("SELECT memory_id FROM automatic_space_memory_queue")
        .fetch_all(pool)
        .await
        .unwrap();
    for id in &ids {
        engine::recompute_memory(pool, id, &spaces, "test-model")
            .await
            .unwrap();
    }
    ids.len()
}

async fn assert_members(pool: &SqlitePool, space: &str, expected: &[&str]) {
    let expected: std::collections::BTreeSet<String> =
        expected.iter().map(|s| s.to_string()).collect();
    assert_eq!(engine::members(pool, space).await.unwrap(), expected);
}

#[tokio::test]
async fn capture_edit_trash_restore_and_tag_enrichment_join_and_leave_live() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    let space = automatic(&pool, vec![Block::tag("coast")]).await;
    insert_memory(&pool, "future", Some("Trip"), None).await;
    drain(&pool).await;
    assert_members(&pool, &space, &[]).await;
    add_tag(&pool, "future", "coast").await;
    assert_eq!(drain(&pool).await, 1);
    assert_members(&pool, &space, &["future"]).await;
    soft_delete(&pool, "future").await;
    drain(&pool).await;
    assert_members(&pool, &space, &[]).await;
    sqlx::query("UPDATE memories SET deleted_at = NULL WHERE id = 'future'")
        .execute(&pool)
        .await
        .unwrap();
    drain(&pool).await;
    assert_members(&pool, &space, &["future"]).await;
    sqlx::query("DELETE FROM memory_tags WHERE memory_id = 'future'")
        .execute(&pool)
        .await
        .unwrap();
    drain(&pool).await;
    assert_members(&pool, &space, &[]).await;
}

#[tokio::test]
async fn hand_edits_survive_query_edits_and_preview_preserves_them() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    for (id, title) in [
        ("removed", "coast mountain"),
        ("hand", "unrelated"),
        ("coast", "coast"),
        ("mountain", "mountain"),
    ] {
        insert_memory(&pool, id, Some(title), None).await;
    }
    let space = automatic(&pool, vec![Block::word("coast")]).await;
    hand_edit(&pool, &space, &["hand".into()], HandEdit::Add)
        .await
        .unwrap();
    hand_edit(&pool, &space, &["removed".into()], HandEdit::Remove)
        .await
        .unwrap();
    assert_members(&pool, &space, &["coast", "hand"]).await;
    let next = query(vec![Block::word("mountain")]);
    let preview = engine::preview(&pool, &space, next.clone(), None)
        .await
        .unwrap();
    assert_eq!(preview.joining, ["mountain"]);
    assert_eq!(preview.leaving, ["coast"]);
    assert_eq!(preview.memory_ids, ["hand", "mountain"]);
    assert_members(&pool, &space, &["coast", "hand"]).await;
    update(&pool, &space, next).await.unwrap();
    engine::recompute_space(&pool, &space, None).await.unwrap();
    assert_members(&pool, &space, &["hand", "mountain"]).await;
    assert!(removed(&pool, &space, "removed").await);
    hand_edit(&pool, &space, &["removed".into()], HandEdit::Restore)
        .await
        .unwrap();
    assert_members(&pool, &space, &["hand", "mountain", "removed"]).await;
    hand_edit(&pool, &space, &["removed".into()], HandEdit::Remove)
        .await
        .unwrap();
    hand_edit(&pool, &space, &["removed".into()], HandEdit::Add)
        .await
        .unwrap();
    update(&pool, &space, query(vec![Block::word("nohit")]))
        .await
        .unwrap();
    engine::recompute_space(&pool, &space, None).await.unwrap();
    assert_members(&pool, &space, &["hand", "removed"]).await;
}

#[tokio::test]
async fn relative_dates_keep_the_saved_absolute_interval_across_days_and_timezones() {
    let zone = chrono::FixedOffset::west_opt(6 * 3600).unwrap();
    let saved_at = zone.with_ymd_and_hms(2026, 11, 14, 20, 0, 0).unwrap();
    for value in ["today", "this week"] {
        let root = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&root.path().join("library.db")).await;
        let pinned = SpaceQuery {
            blocks: vec![Block::date(value)],
            ..SpaceQuery::default()
        }
        .pin(&saved_at)
        .unwrap();
        let range = &pinned.pinned_dates[0];
        insert_memory(&pool, "inside", Some("dated"), None).await;
        insert_memory(&pool, "after", Some("after"), None).await;
        sqlx::query("UPDATE memories SET date_at = CASE id WHEN 'inside' THEN ? ELSE ? END")
            .bind(range.from_ms)
            .bind(range.to_ms)
            .execute(&pool)
            .await
            .unwrap();
        let encoded = SavedQuery::new(pinned.clone()).encode().unwrap();
        let decoded = SavedQuery::read(&encoded)
            .unwrap()
            .query
            .pin(&Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap())
            .unwrap();
        assert_eq!(decoded.pinned_dates[0].from_ms, range.from_ms);
        assert_eq!(decoded.pinned_dates[0].to_ms, range.to_ms);
        assert_eq!(
            engine::matches(&pool, &decoded, None, None)
                .await
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["inside"]
        );
    }
}

#[tokio::test]
async fn text_edits_and_ocr_signals_update_only_the_changed_memory_in_each_space() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    insert_memory(&pool, "stable", Some("lighthouse"), None).await;
    insert_memory(&pool, "scan", Some("scan"), None).await;
    sqlx::query("INSERT INTO voice_meta(memory_id, sample_rate, source) VALUES ('scan', 16000, 'microphone')")
        .execute(&pool).await.unwrap();
    let a = automatic(&pool, vec![Block::word("lighthouse")]).await;
    let b = automatic(&pool, vec![Block::word("mountain")]).await;
    sqlx::query("UPDATE automatic_space_matches SET added_at = 123 WHERE memory_id = 'stable'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM automatic_space_memory_queue")
        .execute(&pool)
        .await
        .unwrap();
    insert_signal(
        &pool,
        "scan",
        "ocr",
        "ocr-test",
        serde_json::json!({"text":"lighthouse"}),
    )
    .await;
    assert_eq!(drain(&pool).await, 1);
    assert_members(&pool, &a, &["scan", "stable"]).await;
    assert_members(&pool, &b, &[]).await;
    let stable: i64 = sqlx::query_scalar(
        "SELECT added_at FROM automatic_space_matches WHERE space_id = ? AND memory_id = 'stable'",
    )
    .bind(&a)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stable, 123);
    sqlx::query("DELETE FROM memory_signals WHERE memory_id = 'scan'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE memories SET title = 'mountain' WHERE id = 'scan'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(drain(&pool).await, 1);
    assert_members(&pool, &a, &["stable"]).await;
    assert_members(&pool, &b, &["scan"]).await;
    sqlx::query("UPDATE voice_meta SET transcript = 'new transcript', transcript_status = 'completed' WHERE memory_id = 'scan'").execute(&pool).await.unwrap();
    assert_eq!(drain(&pool).await, 1);
    assert_members(&pool, &a, &["stable"]).await;
    assert_members(&pool, &b, &["scan"]).await;
}

#[tokio::test]
async fn uncapped_membership_uses_the_search_filters_and_semantic_floors() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    for i in 0..225 {
        let id = format!("word-{i:03}");
        insert_memory(&pool, &id, Some("lighthouse"), None).await;
        add_tag(&pool, &id, "coast").await;
    }
    for (id, v) in [
        ("meaning", vec![1.0, 0.0]),
        ("below-floor", vec![0.1, 0.99]),
        ("wrong-tag", vec![1.0, 0.0]),
    ] {
        insert_memory(&pool, id, Some("picture"), None).await;
        insert_embedding(&pool, id, "test-model", &v).await;
        if id != "wrong-tag" {
            add_tag(&pool, id, "coast").await;
        }
    }
    let index = crate::vectors::VectorIndex::new();
    index.ensure_rebuilt(&pool).await.unwrap();
    let blocks = vec![Block::word("lighthouse"), Block::tag("coast")];
    let embedding = [1.0, 0.0];
    let semantic = || {
        Some(SemanticQuery {
            model_key: "test-model",
            embedding: &embedding,
        })
    };
    let ranked = search_memories(&pool, &index, &blocks, semantic(), None, None)
        .await
        .unwrap();
    assert_eq!(ranked.ids.len(), 200);
    let all = engine::matches(&pool, &query(blocks), semantic(), None)
        .await
        .unwrap();
    assert_eq!(all.len(), 226);
    assert!(all.contains("meaning"));
    assert!(!all.contains("below-floor"));
    assert!(!all.contains("wrong-tag"));
    assert!(ranked.ids.iter().all(|id| all.contains(id)));
}

#[tokio::test]
async fn computed_members_obey_scoped_search_dashboard_pins_and_counts() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    insert_memory(&pool, "member", Some("coast"), None).await;
    let space = automatic(&pool, vec![Block::word("coast")]).await;
    crate::commands::spaces::dashboard::set_visibility(&pool, &space, true)
        .await
        .unwrap();
    sqlx::query("INSERT INTO space_memory_layouts(space_id, memory_id, x, y, is_pinned) VALUES (?, 'member', 42, 13, 1)")
        .bind(&space).execute(&pool).await.unwrap();
    assert_eq!(
        crate::commands::spaces::dashboard::hidden_memory_ids(&pool)
            .await
            .unwrap(),
        ["member"]
    );
    let found = search_memories(
        &pool,
        &crate::vectors::VectorIndex::new(),
        &[],
        None,
        None,
        Some(&space),
    )
    .await
    .unwrap();
    assert_eq!(found.memories[0].id, "member");
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM effective_space_memories sm JOIN space_memory_layouts l USING (space_id, memory_id) WHERE sm.space_id = ? AND l.is_pinned = 1 AND l.x = 42")
        .bind(&space).fetch_one(&pool).await.unwrap();
    assert_eq!(count, 1);
    sqlx::query("UPDATE memories SET title = 'inland' WHERE id = 'member'")
        .execute(&pool)
        .await
        .unwrap();
    drain(&pool).await;
    assert!(crate::commands::spaces::dashboard::hidden_memory_ids(&pool)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn type_has_negation_date_and_colour_use_the_same_candidate_rules() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    insert_memory(&pool, "note", Some("coast"), None).await;
    add_tag(&pool, "note", "coast").await;
    let blocks = vec![
        Block::type_filter(TypeName::Note),
        Block::tag("inland").negate(),
        Block::has(HasName::Tasks).negate(),
    ];
    let all = engine::matches(&pool, &query(blocks.clone()), None, None)
        .await
        .unwrap();
    let ranked = search_memories(
        &pool,
        &crate::vectors::VectorIndex::new(),
        &blocks,
        None,
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        all.into_iter().collect::<Vec<_>>(),
        ranked
            .memories
            .iter()
            .map(|m| m.id.clone())
            .collect::<Vec<_>>()
    );
    let colored = SpaceQuery {
        color: Some("#ff0000".into()),
        ..query(blocks)
    };
    assert!(engine::matches(&pool, &colored, None, None)
        .await
        .unwrap()
        .is_empty());
    let (l, a, b) =
        crate::media::color::quantize_lab(&crate::media::color::rgb_to_lab([255, 0, 0]));
    insert_signal(&pool, "note", "colors", "test-color", serde_json::json!({})).await;
    sqlx::query("INSERT INTO memory_colors(memory_id, signal_id, hex_color, lab_l, lab_a, lab_b, weight) SELECT 'note', id, '#ff0000', ?, ?, ?, 1 FROM memory_signals WHERE memory_id = 'note'")
        .bind(l).bind(a).bind(b).execute(&pool).await.unwrap();
    assert_eq!(
        engine::matches(&pool, &colored, None, Some("note"))
            .await
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        ["note"]
    );
}

pub(crate) async fn removed(pool: &SqlitePool, space: &str, memory: &str) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM space_memory_removals WHERE space_id = ? AND memory_id = ?)",
    )
    .bind(space)
    .bind(memory)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn embedding_enrichment_joins_and_replacement_below_the_floor_leaves_incrementally() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    insert_memory(&pool, "picture", Some("picture"), None).await;
    let space = automatic(&pool, vec![Block::word("lighthouse")]).await;
    assert_members(&pool, &space, &[]).await;
    let text = engine::load(&pool, &space).await.unwrap().encode().unwrap();
    let spaces = [(space.clone(), text, Some(vec![1.0, 0.0]))];
    insert_embedding(&pool, "picture", "test-model", &[1.0, 0.0]).await;
    engine::recompute_memory(&pool, "picture", &spaces, "test-model")
        .await
        .unwrap();
    assert_members(&pool, &space, &["picture"]).await;
    sqlx::query("DELETE FROM memory_signals WHERE memory_id = 'picture'")
        .execute(&pool)
        .await
        .unwrap();
    insert_embedding(&pool, "picture", "test-model", &[0.0, 1.0]).await;
    engine::recompute_memory(&pool, "picture", &spaces, "test-model")
        .await
        .unwrap();
    assert_members(&pool, &space, &[]).await;
}

#[tokio::test]
async fn review_no_op_edits_and_recomputes_do_not_report_membership_changes() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    let space = automatic(&pool, vec![Block::word("coast")]).await;
    insert_memory(&pool, "note", Some("inland"), None).await;
    let text = engine::load(&pool, &space).await.unwrap().encode().unwrap();
    let spaces = [(space.clone(), text, None)];
    assert!(!engine::recompute_memory(&pool, "note", &spaces, "test")
        .await
        .unwrap());
    sqlx::query("UPDATE memories SET title = 'coast' WHERE id = 'note'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(engine::recompute_memory(&pool, "note", &spaces, "test")
        .await
        .unwrap());
    sqlx::query("UPDATE memories SET body = 'an unrelated edit' WHERE id = 'note'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!engine::recompute_memory(&pool, "note", &spaces, "test")
        .await
        .unwrap());
    engine::enqueue_space(&pool, &space).await.unwrap();
    assert!(!engine::recompute_space(&pool, &space, None).await.unwrap());
    update(&pool, &space, query(vec![Block::word("mountain")]))
        .await
        .unwrap();
    assert!(engine::recompute_space(&pool, &space, None).await.unwrap());
    update(&pool, &space, query(vec![Block::word("coast")]))
        .await
        .unwrap();
    assert!(engine::recompute_space(&pool, &space, None).await.unwrap());
    sqlx::query("UPDATE memories SET title = 'inland' WHERE id = 'note'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(engine::recompute_memory(&pool, "note", &spaces, "test")
        .await
        .unwrap());
    assert_members(&pool, &space, &[]).await;
}

#[tokio::test]
async fn review_an_unreadable_query_does_not_stop_a_healthy_spaces_incremental_update() {
    for extra_field in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&root.path().join("library.db")).await;
        let space = automatic(&pool, vec![Block::word("coast")]).await;
        let good = engine::load(&pool, &space).await.unwrap().encode().unwrap();
        let mut bad: serde_json::Value = serde_json::from_str(&good).unwrap();
        if extra_field {
            bad["future_field"] = serde_json::json!(true);
        } else {
            bad["query"]["blocks"] = serde_json::json!([{"kind":"type","values":["unknown"],"negated":false,"exact":false}]);
        }
        let bad = bad.to_string();
        insert_memory(&pool, "note", Some("coast"), None).await;
        let result = engine::recompute_memory(
            &pool,
            "note",
            &[("bad".into(), bad, None), (space.clone(), good, None)],
            "test",
        )
        .await;
        assert!(result.unwrap());
        assert_members(&pool, &space, &["note"]).await;
    }
}

#[tokio::test]
async fn review_bulk_add_keeps_available_memories_when_other_ids_are_unavailable() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    insert_memory(&pool, "available", Some("coast"), None).await;
    insert_memory(&pool, "trashed", Some("coast"), None).await;
    soft_delete(&pool, "trashed").await;
    sqlx::query("INSERT INTO spaces(id, slug) VALUES ('manual', 'manual')")
        .execute(&pool)
        .await
        .unwrap();
    hand_edit(
        &pool,
        "manual",
        &["available".into(), "trashed".into(), "missing".into()],
        HandEdit::Add,
    )
    .await
    .unwrap();
    assert_members(&pool, "manual", &["available"]).await;
}

#[tokio::test]
async fn automatic_space_slugs_carry_no_part_of_the_name_or_query() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    for name in [Some("Coast & Sea".to_string()), None] {
        let (id, slug) = save(&pool, name, query(vec![Block::word("coast")]))
            .await
            .unwrap();
        assert_eq!(slug, format!("space-{}", &id[..8]));
    }
}

#[tokio::test]
async fn staged_restores_preview_without_writing_and_commit_with_the_query() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    insert_memory(&pool, "removed", Some("coast"), None).await;
    insert_memory(&pool, "hand", Some("inland"), None).await;
    let id = automatic(&pool, vec![Block::word("coast")]).await;
    hand_edit(&pool, &id, &["hand".into()], HandEdit::Add)
        .await
        .unwrap();
    hand_edit(&pool, &id, &["removed".into()], HandEdit::Remove)
        .await
        .unwrap();
    let preview = engine::preview_restoring(
        &pool,
        &id,
        query(vec![Block::word("coast")]),
        None,
        &["removed".into()],
    )
    .await
    .unwrap();
    assert_eq!(preview.joining, ["removed"]);
    assert_eq!(preview.hand_added, ["hand"]);
    assert_members(&pool, &id, &["hand"]).await;
    let undone = engine::preview(&pool, &id, query(vec![Block::word("coast")]), None)
        .await
        .unwrap();
    assert!(undone.joining.is_empty());
    crate::commands::spaces::automatic::update_restoring(
        &pool,
        &id,
        query(vec![Block::word("inland")]),
        &["removed".into()],
    )
    .await
    .unwrap();
    engine::recompute_space(&pool, &id, None).await.unwrap();
    assert_members(&pool, &id, &["hand"]).await;
    update(&pool, &id, query(vec![Block::word("coast")]))
        .await
        .unwrap();
    engine::recompute_space(&pool, &id, None).await.unwrap();
    assert_members(&pool, &id, &["hand", "removed"]).await;
}

#[tokio::test]
async fn explicitly_empty_automatic_space_name_stays_unnamed() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    let (id, slug) = save(&pool, Some("".into()), query(vec![Block::word("coast")]))
        .await
        .unwrap();
    let name: Option<String> = sqlx::query_scalar("SELECT name FROM spaces WHERE id = ?")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(name.is_none());
    assert!(slug.starts_with("space-"));
}

#[tokio::test]
async fn restoring_a_hand_added_nonmatch_preserves_its_original_membership() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    insert_memory(&pool, "hand", Some("inland"), None).await;
    let id = automatic(&pool, vec![Block::word("coast")]).await;
    hand_edit(&pool, &id, &["hand".into()], HandEdit::Add)
        .await
        .unwrap();
    hand_edit(&pool, &id, &["hand".into()], HandEdit::Remove)
        .await
        .unwrap();
    update(&pool, &id, query(vec![Block::word("sea")]))
        .await
        .unwrap();
    engine::recompute_space(&pool, &id, None).await.unwrap();
    assert_members(&pool, &id, &[]).await;
    let draft = engine::preview_restoring(
        &pool,
        &id,
        query(vec![Block::word("sea")]),
        None,
        &["hand".into()],
    )
    .await
    .unwrap();
    assert_eq!(draft.joining, ["hand"]);
    assert_members(&pool, &id, &[]).await;
    hand_edit(&pool, &id, &["hand".into()], HandEdit::Restore)
        .await
        .unwrap();
    assert_members(&pool, &id, &["hand"]).await;
}

#[tokio::test]
async fn preview_hydration_has_no_rank_cap_and_omits_newly_trashed_rows() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    sqlx::query("WITH RECURSIVE numbers(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM numbers WHERE n < 505) INSERT INTO memories(id, type, title) SELECT printf('note-%04d', n), 'note', 'coast' FROM numbers").execute(&pool).await.unwrap();
    let id = automatic(&pool, vec![Block::word("coast")]).await;
    let preview = engine::preview(&pool, &id, query(vec![Block::word("coast")]), None)
        .await
        .unwrap();
    assert_eq!(preview.memory_ids.len(), 505);
    assert_eq!(preview.memories.len(), 505);
    assert!(preview.found_by_meaning.is_empty());
    let requested: Vec<_> = preview
        .memories
        .iter()
        .map(|memory| memory.id.clone())
        .collect();
    sqlx::query("UPDATE memories SET deleted_at = 1 WHERE id = 'note-0001'")
        .execute(&pool)
        .await
        .unwrap();
    let loaded = crate::search::memory_search::hydrate_ids(&pool, requested)
        .await
        .unwrap();
    assert_eq!(loaded.len(), 504);
    assert!(!loaded.iter().any(|memory| memory.id == "note-0001"));
}

#[tokio::test]
async fn captured_link_page_text_joins_and_replacement_leaves_incrementally_like_main_search() {
    let root = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&root.path().join("library.db")).await;
    let link = crate::links::store::create(
        &pool,
        crate::links::model::CreateLinkInput {
            url: "https://example.com/page".into(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let blocks = vec![Block::word("coast")];
    let space = automatic(&pool, blocks.clone()).await;
    drain(&pool).await;
    assert_members(&pool, &space, &[]).await;
    let index = crate::vectors::VectorIndex::new();
    for (text, expected) in [
        ("A coast inside captured page text", true),
        ("A mountain instead", false),
    ] {
        let details = crate::links::model::LinkDetails {
            readable_text: text.into(),
            ..Default::default()
        };
        sqlx::query("UPDATE memories SET payload_json = ? WHERE id = ?")
            .bind(serde_json::to_string(&details).unwrap())
            .bind(&link.memory_id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(drain(&pool).await, 1);
        let found = search_memories(&pool, &index, &blocks, None, None, None)
            .await
            .unwrap();
        assert_eq!(
            found
                .memories
                .iter()
                .any(|memory| memory.id == link.memory_id),
            expected
        );
        assert_eq!(
            engine::members(&pool, &space)
                .await
                .unwrap()
                .contains(&link.memory_id),
            expected
        );
    }
}
