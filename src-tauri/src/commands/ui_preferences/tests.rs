use super::*;
use serde_json::json;

const NOW: u64 = 1_800_000_000_000;

async fn pool() -> (tempfile::TempDir, SqlitePool) {
    let work = tempfile::tempdir().unwrap();
    let pool = crate::testing::migrated_pool(&work.path().join("preferences.db")).await;
    (work, pool)
}

fn legacy() -> HashMap<String, Option<String>> {
    [
        ("nostuva:scene", "off".to_string()),
        ("nostuva:scene-motion", "calm".to_string()),
        ("nostuva:scene-time", "lock".to_string()),
        ("nostuva:scene-hour", "7.24".to_string()),
        (
            "nostuva.writing-space",
            json!({"countMode":"words","panelSection":"note"}).to_string(),
        ),
        ("nostuva.keyboard-height", "355.5".to_string()),
        ("nostuva.panel-placement", "floating".to_string()),
        (
            "nostuva.counter.confirmedPastDays",
            json!(["memory:2026-11-15"]).to_string(),
        ),
        (
            "nostuva.posterFailures.v1",
            json!({"video:attachment":{"at":NOW-1000,"strikes":2}}).to_string(),
        ),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), Some(value)))
    .collect()
}

#[test]
fn initializes_all_nine_values_in_the_local_metadata_store() {
    tauri::async_runtime::block_on(async {
        let (_work, pool) = pool().await;
        let preferences = initialize(&pool, &legacy(), NOW).await.unwrap();
        assert!(!preferences.scene_enabled);
        assert_eq!(preferences.scene_motion, "calm");
        assert_eq!(preferences.scene_time, "lock");
        assert_eq!(preferences.scene_hour, 7.0);
        assert_eq!(preferences.writing_space.count_mode, "words");
        assert_eq!(preferences.writing_space.panel_section, "note");
        assert_eq!(preferences.keyboard_height, Some(355.5));
        assert_eq!(preferences.panel_placement, "floating");
        assert_eq!(preferences.confirmed_past_days, ["memory:2026-11-15"]);
        assert_eq!(preferences.poster_failures["video:attachment"].strikes, 2);
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM app_meta WHERE key LIKE 'ui_preferences.%'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 10);
        let memories: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(memories, 0);
    });
}

#[test]
fn malformed_fields_default_independently_and_bad_entries_are_dropped() {
    tauri::async_runtime::block_on(async {
        let (_work, pool) = pool().await;
        let mut input = legacy();
        input.insert(
            "nostuva:scene-motion".to_string(),
            Some("unexpected".to_string()),
        );
        input.insert("nostuva:scene-hour".to_string(), Some("NaN".to_string()));
        input.insert(
            "nostuva.keyboard-height".to_string(),
            Some("601".to_string()),
        );
        input.insert(
            "nostuva.writing-space".to_string(),
            Some(json!({"countMode":5,"panelSection":"note"}).to_string()),
        );
        input.insert(
            "nostuva.counter.confirmedPastDays".to_string(),
            Some(
                json!([
                    false,
                    "memory:2026-11-15",
                    "memory:2026-02-30",
                    "memory:2026-11-15"
                ])
                .to_string(),
            ),
        );
        input.insert("nostuva.posterFailures.v1".to_string(), Some(json!({"valid":{"at":NOW-1,"strikes":1},"bad":{"at":"1","strikes":2},"expired":{"at":NOW-14*24*60*60*1000,"strikes":2},"future":{"at":NOW+1,"strikes":2}}).to_string()));
        let result = initialize(&pool, &input, NOW).await.unwrap();
        assert_eq!(result.scene_motion, "full");
        assert_eq!(result.scene_time, "lock");
        assert_eq!(result.scene_hour, 18.0);
        assert_eq!(result.keyboard_height, None);
        assert_eq!(result.writing_space.count_mode, "characters");
        assert_eq!(result.writing_space.panel_section, "note");
        assert_eq!(result.confirmed_past_days, ["memory:2026-11-15"]);
        assert_eq!(result.poster_failures.len(), 1);
        assert!(result.poster_failures.contains_key("valid"));
    });
}

#[test]
fn existing_native_values_win_and_a_committed_migration_never_reimports() {
    tauri::async_runtime::block_on(async {
        let (_work, pool) = pool().await;
        crate::app_meta::write_meta(
            &pool,
            &UiPreferenceKey::SceneMotion.storage_key(),
            "\"still\"",
        )
        .await
        .unwrap();
        let initial = initialize(&pool, &legacy(), NOW).await.unwrap();
        assert_eq!(initial.scene_motion, "still");
        save(&pool, UiPreferenceKey::SceneMotion, json!("full"), NOW)
            .await
            .unwrap();
        let mut stale = legacy();
        stale.insert("nostuva:scene".to_string(), Some("on".to_string()));
        let restarted = initialize(&pool, &stale, NOW).await.unwrap();
        assert_eq!(restarted.scene_motion, "full");
        assert!(!restarted.scene_enabled);
        assert_eq!(restarted.confirmed_past_days, initial.confirmed_past_days);
    });
}

#[test]
fn failure_before_marker_rolls_back_values_and_can_retry() {
    tauri::async_runtime::block_on(async {
        let (_work, pool) = pool().await;
        sqlx::raw_sql("CREATE TRIGGER fail_preference_marker BEFORE INSERT ON app_meta WHEN NEW.key='ui_preferences.migrated' BEGIN SELECT RAISE(ABORT,'synthetic marker failure'); END;").execute(&pool).await.unwrap();
        assert!(initialize(&pool, &legacy(), NOW).await.is_err());
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM app_meta WHERE key LIKE 'ui_preferences.%'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 0);
        sqlx::query("DROP TRIGGER fail_preference_marker")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            initialize(&pool, &legacy(), NOW)
                .await
                .unwrap()
                .scene_motion,
            "calm"
        );
    });
}

#[test]
fn updates_require_initialization_and_reject_invalid_values_without_replacement() {
    tauri::async_runtime::block_on(async {
        let (_work, pool) = pool().await;
        assert!(save(&pool, UiPreferenceKey::SceneHour, json!(20), NOW)
            .await
            .is_err());
        initialize(&pool, &HashMap::new(), NOW).await.unwrap();
        assert!(save(&pool, UiPreferenceKey::SceneHour, json!(24), NOW)
            .await
            .is_err());
        save(&pool, UiPreferenceKey::SceneHour, json!(20.5), NOW)
            .await
            .unwrap();
        let result = initialize(&pool, &legacy(), NOW).await.unwrap();
        assert_eq!(result.scene_hour, 20.5);
        assert_eq!(result.scene_motion, "full");
        assert!(serde_json::from_value::<UiPreferenceKey>(json!("unexpected")).is_err());
    });
}

#[test]
fn migration_limits_are_bounded_without_losing_other_valid_fields() {
    tauri::async_runtime::block_on(async {
        let (_work, pool) = pool().await;
        let mut input = legacy();
        input.insert(
            "nostuva.writing-space".to_string(),
            Some(" ".repeat(MAX_VALUE_BYTES + 1)),
        );
        input.insert(
            "nostuva.counter.confirmedPastDays".to_string(),
            Some(json!(vec!["memory:2026-11-15"; 10_001]).to_string()),
        );
        let values: Map<String, Value> = (0..2_001)
            .map(|index| {
                (
                    format!("video:{index:04}"),
                    json!({"at":NOW-index,"strikes":2}),
                )
            })
            .collect();
        input.insert(
            "nostuva.posterFailures.v1".to_string(),
            Some(Value::Object(values).to_string()),
        );
        let result = initialize(&pool, &input, NOW).await.unwrap();
        assert_eq!(result.writing_space.count_mode, "characters");
        assert_eq!(result.confirmed_past_days, ["memory:2026-11-15"]);
        assert_eq!(result.scene_motion, "calm");
        assert_eq!(result.poster_failures.len(), 2_000);
        assert!(result.poster_failures.contains_key("video:0000"));
        assert!(!result.poster_failures.contains_key("video:2000"));
    });
}

#[test]
fn confirmation_migration_and_saves_keep_newest_distinct_entries() {
    tauri::async_runtime::block_on(async {
        let (_work, pool) = pool().await;
        let first = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let values: Vec<String> = (0..10_002)
            .map(|offset| format!("memory:{}", first + chrono::Duration::days(offset)))
            .collect();
        let input = [(
            "nostuva.counter.confirmedPastDays".to_string(),
            Some(json!(values).to_string()),
        )]
        .into_iter()
        .collect();
        let result = initialize(&pool, &input, NOW).await.unwrap();
        assert_eq!(result.confirmed_past_days.len(), 10_000);
        assert_eq!(result.confirmed_past_days[0], values[10_001]);
        assert!(!result.confirmed_past_days.contains(&values[0]));
        assert!(!result.confirmed_past_days.contains(&values[1]));
        let newest = format!("memory:{}", first + chrono::Duration::days(10_002));
        let mut edited = values.clone();
        edited.push(newest.clone());
        let saved = save(
            &pool,
            UiPreferenceKey::ConfirmedPastDays,
            json!(edited),
            NOW,
        )
        .await
        .unwrap();
        assert_eq!(saved.as_array().unwrap().len(), 10_000);
        assert_eq!(saved[0], json!(newest));
        let reloaded = initialize(&pool, &HashMap::new(), NOW).await.unwrap();
        assert_eq!(reloaded.confirmed_past_days.len(), 10_000);
        assert_eq!(reloaded.confirmed_past_days[0], newest);
        assert!(!reloaded.confirmed_past_days.contains(&values[2]));
    });
}

#[test]
fn reads_require_migration_and_never_initialize_or_reimport() {
    tauri::async_runtime::block_on(async {
        let (_work, pool) = pool().await;
        assert_eq!(
            read(&pool, NOW).await.unwrap_err(),
            "ui_preferences_not_initialized"
        );
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM app_meta WHERE key LIKE 'ui_preferences.%'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 0);
        initialize(&pool, &legacy(), NOW).await.unwrap();
        save(&pool, UiPreferenceKey::SceneEnabled, json!(true), NOW)
            .await
            .unwrap();
        let preferences = read(&pool, NOW).await.unwrap();
        assert!(preferences.scene_enabled);
        assert_eq!(preferences.keyboard_height, Some(355.5));
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM app_meta WHERE key LIKE 'ui_preferences.%'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 10);
    });
}
