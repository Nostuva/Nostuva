use chrono::{NaiveDate, TimeZone, Utc};
use sqlx::{Row, SqlitePool};
use tempfile::TempDir;

use super::{change_counter_kind, convert_due_counters, set_continue_as_since};
use crate::aggregate::{
    apply_memory_aggregate, read_memory_aggregate, CounterKind, MemoryAggregateV1, Package,
};
use crate::testing;

struct Library {
    _work: TempDir,
    pool: SqlitePool,
}

impl Library {
    async fn new() -> Self {
        let work = tempfile::tempdir().unwrap();
        let pool = testing::migrated_pool(&work.path().join("library.db")).await;
        Self { _work: work, pool }
    }

    async fn counter(
        &self,
        id: &str,
        kind: &str,
        start: &str,
        target: Option<&str>,
        timezone: Option<&str>,
        continue_as_since: i64,
    ) {
        sqlx::query("INSERT INTO memories (id, type, title) VALUES ($1, 'counter', $1)")
            .bind(id)
            .execute(&self.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO counter_meta (memory_id, kind, start_date, target_date, timezone,
                                       continue_as_since)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(kind)
        .bind(start)
        .bind(target)
        .bind(timezone)
        .bind(continue_as_since)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn row(&self, id: &str) -> sqlx::sqlite::SqliteRow {
        sqlx::query("SELECT * FROM counter_meta WHERE memory_id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn snapshot(&self) -> String {
        sqlx::query_scalar(
            "SELECT quote(kind) || quote(start_date) || quote(target_date) || quote(origin_kind)
                    || quote(origin_start_date) || quote(origin_target_date)
                    || quote(converted_at) || quote(updated_at)
             FROM counter_meta",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn kind(&self, id: &str) -> String {
        self.row(id).await.get("kind")
    }
}

fn utc_ms(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
        .unwrap()
        .timestamp_millis()
}

#[test]
fn a_streak_refuses_every_kind_change_in_the_service_and_in_the_schema() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter("streak", "increase_manual", "2026-10-01", None, None, 1)
            .await;

        for kind in [
            CounterKind::IncreaseAuto,
            CounterKind::Decrease,
            CounterKind::IncreaseManual,
        ] {
            let result = change_counter_kind(&library.pool, "streak", kind, 5).await;
            assert!(result.is_err(), "{kind:?}");
        }

        for kind in ["increase_auto", "decrease"] {
            let raw = sqlx::query("UPDATE counter_meta SET kind = $1 WHERE memory_id = 'streak'")
                .bind(kind)
                .execute(&library.pool)
                .await;
            assert!(raw.is_err(), "{kind}");
        }
        assert_eq!(library.kind("streak").await, "increase_manual");
    });
}

#[test]
fn no_counter_can_become_a_streak() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter("since", "increase_auto", "2026-10-01", None, None, 1)
            .await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-01",
                Some("2026-12-01"),
                None,
                1,
            )
            .await;

        for id in ["since", "until"] {
            assert!(
                change_counter_kind(&library.pool, id, CounterKind::IncreaseManual, 5)
                    .await
                    .is_err()
            );
            let raw = sqlx::query(
                "UPDATE counter_meta SET kind = 'increase_manual' WHERE memory_id = $1",
            )
            .bind(id)
            .execute(&library.pool)
            .await;
            assert!(raw.is_err(), "{id}");
        }
    });
}

#[test]
fn days_since_and_days_until_swap_and_drop_the_countdown_state() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-01",
                Some("2026-12-01"),
                None,
                1,
            )
            .await;

        change_counter_kind(&library.pool, "until", CounterKind::IncreaseAuto, 5)
            .await
            .unwrap();
        let row = library.row("until").await;
        assert_eq!(row.get::<String, _>("kind"), "increase_auto");
        assert_eq!(row.get::<Option<String>, _>("target_date"), None);

        change_counter_kind(&library.pool, "until", CounterKind::Decrease, 6)
            .await
            .unwrap();
        assert_eq!(library.kind("until").await, "decrease");
    });
}

#[test]
fn a_manual_switch_back_forgets_where_a_converted_counter_came_from() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("UTC"),
                1,
            )
            .await;
        convert_due_counters(&library.pool, utc_ms(2026, 11, 2, 12, 0))
            .await
            .unwrap();
        assert!(library
            .row("until")
            .await
            .get::<Option<i64>, _>("converted_at")
            .is_some());

        change_counter_kind(&library.pool, "until", CounterKind::Decrease, 9)
            .await
            .unwrap();
        let row = library.row("until").await;
        assert_eq!(row.get::<Option<String>, _>("origin_kind"), None);
        assert_eq!(row.get::<Option<i64>, _>("converted_at"), None);
    });
}

#[test]
fn a_countdown_continues_as_days_since_and_remembers_its_countdown() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("UTC"),
                1,
            )
            .await;
        let at = utc_ms(2026, 11, 1, 8, 30);

        let converted = convert_due_counters(&library.pool, at).await.unwrap();

        assert_eq!(converted, vec!["until".to_string()]);
        let row = library.row("until").await;
        assert_eq!(row.get::<String, _>("kind"), "increase_auto");
        assert_eq!(row.get::<String, _>("start_date"), "2026-10-31");
        assert_eq!(row.get::<Option<String>, _>("target_date"), None);
        assert_eq!(
            row.get::<Option<String>, _>("origin_kind").unwrap(),
            "decrease"
        );
        assert_eq!(row.get::<String, _>("origin_start_date"), "2026-10-12");
        assert_eq!(row.get::<String, _>("origin_target_date"), "2026-10-31");
        let end_of_target_day = utc_ms(2026, 11, 1, 0, 0);
        assert_eq!(row.get::<i64, _>("converted_at"), end_of_target_day);
        assert_eq!(row.get::<i64, _>("updated_at"), end_of_target_day);
    });
}

#[test]
fn two_devices_converting_at_different_times_write_the_same_row() {
    tauri::async_runtime::block_on(async {
        let first = Library::new().await;
        let second = Library::new().await;
        for library in [&first, &second] {
            library
                .counter(
                    "until",
                    "decrease",
                    "2026-10-12",
                    Some("2026-10-31"),
                    Some("Pacific/Auckland"),
                    1,
                )
                .await;
        }

        convert_due_counters(&first.pool, utc_ms(2026, 10, 31, 11, 1))
            .await
            .unwrap();
        convert_due_counters(&second.pool, utc_ms(2026, 11, 14, 3, 30))
            .await
            .unwrap();

        assert_eq!(first.snapshot().await, second.snapshot().await);
        let auckland_midnight = utc_ms(2026, 10, 31, 11, 0);
        assert_eq!(
            first.row("until").await.get::<i64, _>("converted_at"),
            auckland_midnight
        );
        assert_eq!(
            second.row("until").await.get::<i64, _>("converted_at"),
            auckland_midnight
        );
    });
}

#[test]
fn the_target_day_itself_still_counts_down() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("UTC"),
                1,
            )
            .await;

        let last_moment = utc_ms(2026, 10, 31, 23, 59);
        assert!(convert_due_counters(&library.pool, last_moment)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(library.kind("until").await, "decrease");

        let first_moment = utc_ms(2026, 11, 1, 0, 0);
        assert_eq!(
            convert_due_counters(&library.pool, first_moment)
                .await
                .unwrap()
                .len(),
            1
        );
    });
}

#[test]
fn the_day_ends_in_the_counters_own_timezone() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "auckland",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("Pacific/Auckland"),
                1,
            )
            .await;
        library
            .counter(
                "honolulu",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("Pacific/Honolulu"),
                1,
            )
            .await;

        let at = utc_ms(2026, 10, 31, 12, 0);
        let converted = convert_due_counters(&library.pool, at).await.unwrap();

        assert_eq!(converted, vec!["auckland".to_string()]);
        assert_eq!(library.kind("auckland").await, "increase_auto");
        assert_eq!(library.kind("honolulu").await, "decrease");

        let honolulu_next_day = utc_ms(2026, 11, 1, 10, 0);
        let converted = convert_due_counters(&library.pool, honolulu_next_day)
            .await
            .unwrap();
        assert_eq!(converted, vec!["honolulu".to_string()]);
    });
}

#[test]
fn converting_twice_changes_nothing_the_second_time() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("UTC"),
                1,
            )
            .await;
        let first = utc_ms(2026, 11, 1, 0, 5);
        convert_due_counters(&library.pool, first).await.unwrap();
        let before = library.row("until").await;
        let before: (String, String, i64, i64) = (
            before.get("kind"),
            before.get("start_date"),
            before.get("converted_at"),
            before.get("updated_at"),
        );

        let later = utc_ms(2026, 11, 20, 9, 0);
        let converted = convert_due_counters(&library.pool, later).await.unwrap();

        assert!(converted.is_empty());
        let after = library.row("until").await;
        assert_eq!(
            (
                after.get::<String, _>("kind"),
                after.get::<String, _>("start_date"),
                after.get::<i64, _>("converted_at"),
                after.get::<i64, _>("updated_at"),
            ),
            before
        );
    });
}

#[test]
fn with_the_switch_off_the_countdown_stays_a_countdown() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("UTC"),
                0,
            )
            .await;

        let converted = convert_due_counters(&library.pool, utc_ms(2027, 3, 1, 0, 0))
            .await
            .unwrap();

        assert!(converted.is_empty());
        let row = library.row("until").await;
        assert_eq!(row.get::<String, _>("kind"), "decrease");
        assert_eq!(row.get::<String, _>("target_date"), "2026-10-31");
        assert_eq!(row.get::<Option<i64>, _>("converted_at"), None);
    });
}

#[test]
fn turning_the_switch_on_later_converts_a_countdown_already_past() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("UTC"),
                0,
            )
            .await;
        let at = utc_ms(2026, 11, 3, 0, 0);
        assert!(convert_due_counters(&library.pool, at)
            .await
            .unwrap()
            .is_empty());

        set_continue_as_since(&library.pool, "until", true, at)
            .await
            .unwrap();

        assert_eq!(
            convert_due_counters(&library.pool, at).await.unwrap(),
            vec!["until".to_string()]
        );
    });
}

#[test]
fn only_a_days_until_counter_has_the_switch() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter("streak", "increase_manual", "2026-10-01", None, None, 1)
            .await;
        library
            .counter("since", "increase_auto", "2026-10-01", None, None, 1)
            .await;

        for id in ["streak", "since"] {
            assert!(set_continue_as_since(&library.pool, id, false, 5)
                .await
                .is_err());
        }
    });
}

#[test]
fn a_countdown_without_a_date_or_in_the_trash_is_left_alone() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter("undated", "decrease", "2026-10-01", None, Some("UTC"), 1)
            .await;
        library
            .counter(
                "trashed",
                "decrease",
                "2026-10-01",
                Some("2026-10-05"),
                Some("UTC"),
                1,
            )
            .await;
        sqlx::query("UPDATE memories SET deleted_at = 1 WHERE id = 'trashed'")
            .execute(&library.pool)
            .await
            .unwrap();

        let converted = convert_due_counters(&library.pool, utc_ms(2026, 11, 1, 0, 0))
            .await
            .unwrap();

        assert!(converted.is_empty());
        assert_eq!(library.kind("undated").await, "decrease");
        assert_eq!(library.kind("trashed").await, "decrease");
    });
}

#[test]
fn a_converted_counter_syncs_with_its_history_intact() {
    tauri::async_runtime::block_on(async {
        let source = Library::new().await;
        source
            .counter(
                "until",
                "decrease",
                "2026-10-12",
                Some("2026-10-31"),
                Some("UTC"),
                1,
            )
            .await;
        let at = utc_ms(2026, 11, 1, 0, 5);
        convert_due_counters(&source.pool, at).await.unwrap();

        let aggregate = {
            let mut conn = source.pool.acquire().await.unwrap();
            read_memory_aggregate(&mut conn, "until")
                .await
                .unwrap()
                .unwrap()
        };
        let counter = aggregate.counter.clone().unwrap();
        assert_eq!(counter.kind, CounterKind::IncreaseAuto);
        assert_eq!(counter.origin_kind, Some(CounterKind::Decrease));
        assert_eq!(counter.origin_start_date.as_deref(), Some("2026-10-12"));
        assert_eq!(counter.origin_target_date.as_deref(), Some("2026-10-31"));
        assert_eq!(counter.converted_at, Some(utc_ms(2026, 11, 1, 0, 0)));
        assert_eq!(counter.continue_as_since, 1);

        let bytes = aggregate.encode().unwrap();
        let decoded = MemoryAggregateV1::decode(&bytes).unwrap();
        assert_eq!(decoded, aggregate);

        let target = Library::new().await;
        let mut tx = target.pool.begin().await.unwrap();
        apply_memory_aggregate(&mut tx, &decoded).await.unwrap();
        tx.commit().await.unwrap();

        let row = target.row("until").await;
        assert_eq!(row.get::<String, _>("kind"), "increase_auto");
        assert_eq!(row.get::<String, _>("start_date"), "2026-10-31");
        assert_eq!(row.get::<String, _>("origin_target_date"), "2026-10-31");
        assert_eq!(row.get::<i64, _>("converted_at"), utc_ms(2026, 11, 1, 0, 0));
        assert_eq!(
            NaiveDate::parse_from_str(&row.get::<String, _>("origin_start_date"), "%Y-%m-%d")
                .unwrap(),
            NaiveDate::from_ymd_opt(2026, 10, 12).unwrap()
        );
    });
}

#[test]
fn a_countdown_dated_tomorrow_in_its_zone_does_not_convert_early() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .counter(
                "until",
                "decrease",
                "2026-10-12",
                Some("2026-11-01"),
                Some("America/Los_Angeles"),
                1,
            )
            .await;
        let at = utc_ms(2026, 11, 1, 5, 0);
        assert!(convert_due_counters(&library.pool, at)
            .await
            .unwrap()
            .is_empty());
        let next_day_local = utc_ms(2026, 11, 2, 9, 0);
        assert_eq!(
            convert_due_counters(&library.pool, next_day_local)
                .await
                .unwrap()
                .len(),
            1
        );
    });
}
