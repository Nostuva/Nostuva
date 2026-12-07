use std::collections::BTreeMap;

use sqlx::{Row, SqlitePool};

use super::fixture::{hash_of, Library, MEMORY_IDS, SPACE_ID, TAG_NAME};
use crate::aggregate::{
    read_memory_aggregate, read_space_descriptor, read_tag_descriptor, ColumnClass, DateSource,
    MemoryAggregateV1, Package, SpaceDescriptorV1, TableRule, TagDescriptorV1, SCHEMA_RULES,
};

fn row_filter(table: &str) -> &'static str {
    match table {
        "memory_signals" => "WHERE t.signal_type != 'embedding'",
        "schedule_occurrences" => {
            "WHERE t.id IN (SELECT occurrence_id FROM todo_reset_events WHERE occurrence_id IS NOT NULL)"
        }
        _ => "",
    }
}

fn is_compared(class: ColumnClass) -> bool {
    matches!(
        class,
        ColumnClass::Carried(_) | ColumnClass::Owner | ColumnClass::Reference(_)
    )
}

pub fn compared_columns() -> Vec<(&'static str, &'static str, ColumnClass)> {
    let mut columns = Vec::new();
    for (table, rule) in SCHEMA_RULES {
        if let TableRule::Synced(rules) = rule {
            for rule in rules.iter().filter(|r| is_compared(r.class)) {
                columns.push((*table, rule.name, rule.class));
            }
        }
    }
    columns
}

pub async fn dump_synced_columns(pool: &SqlitePool) -> BTreeMap<String, Vec<String>> {
    let mut by_table: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (table, column, class) in compared_columns() {
        let expression = match class {
            ColumnClass::Reference(_) => {
                format!("quote((SELECT content_hash FROM attachments WHERE id = t.\"{column}\"))")
            }
            _ => format!("quote(t.\"{column}\")"),
        };
        by_table.entry(table).or_default().push(expression);
    }
    let mut dump = BTreeMap::new();
    for (table, expressions) in by_table {
        let order: Vec<String> = (1..=expressions.len()).map(|n| n.to_string()).collect();
        let sql = format!(
            "SELECT {} FROM {table} t {} ORDER BY {}",
            expressions.join(", "),
            row_filter(table),
            order.join(", ")
        );
        let rows = sqlx::query(&sql).fetch_all(pool).await.unwrap();
        let lines = rows
            .iter()
            .map(|row| {
                (0..expressions.len())
                    .map(|i| row.try_get::<String, _>(i).unwrap())
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .collect();
        dump.insert(table.to_string(), lines);
    }
    dump
}

async fn encoded(library: &Library, id: &str) -> Vec<u8> {
    library.read(id).await.unwrap().encode().unwrap()
}

#[test]
fn every_memory_kind_round_trips_byte_stable_through_a_fresh_database() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;

        let mut first_bytes = BTreeMap::new();
        for id in MEMORY_IDS {
            let bytes = encoded(&source, id).await;
            let decoded = MemoryAggregateV1::decode(&bytes).unwrap();
            assert_eq!(decoded.encode().unwrap(), bytes, "{id} re-encode");
            assert_eq!(decoded, source.read(id).await.unwrap(), "{id} decode");
            first_bytes.insert(id, bytes);
        }

        source.copy_all_memories_to(&target).await;

        for id in MEMORY_IDS {
            assert_eq!(
                encoded(&target, id).await,
                first_bytes[id],
                "{id} after apply"
            );
        }
        assert_eq!(
            dump_synced_columns(&target.pool).await,
            dump_synced_columns(&source.pool).await
        );
    });
}

async fn memory_dates(library: &Library, id: &str) -> (i64, i64, String) {
    let row = sqlx::query("SELECT created_at, date_at, date_source FROM memories WHERE id = $1")
        .bind(id)
        .fetch_one(&library.pool)
        .await
        .unwrap();
    (
        row.get("created_at"),
        row.get("date_at"),
        row.get("date_source"),
    )
}

#[test]
fn a_memory_date_travels_apart_from_the_saved_time() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        source
            .exec("UPDATE memories SET date_at = 1650000000000, date_source = 'capture' WHERE id = 'note-1'")
            .await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        source.copy_all_memories_to(&target).await;

        assert_eq!(
            memory_dates(&target, "note-1").await,
            (1_700_000_000_000, 1_650_000_000_000, "capture".to_string())
        );
        let aggregate = target.read("note-1").await.unwrap();
        assert_eq!(aggregate.memory.date_at, 1_650_000_000_000);
        assert_eq!(aggregate.memory.date_source, DateSource::Capture);
    });
}

#[test]
fn a_changed_memory_date_overwrites_the_older_one_on_apply() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        source.copy_all_memories_to(&target).await;

        source
            .exec("UPDATE memories SET date_at = 1600000000000, date_source = 'saved' WHERE id = 'note-1'")
            .await;
        target.apply(&source.read("note-1").await.unwrap()).await;

        assert_eq!(
            memory_dates(&target, "note-1").await,
            (1_700_000_000_000, 1_600_000_000_000, "saved".to_string())
        );
    });
}

#[test]
fn a_memory_date_outside_the_three_sources_is_refused_by_the_schema() {
    tauri::async_runtime::block_on(async {
        let library = Library::empty().await;
        let refused = sqlx::query(
            "INSERT INTO memories (id, type, date_source) VALUES ('x', 'note', 'guess')",
        )
        .execute(&library.pool)
        .await;
        assert!(refused.is_err());
    });
}

#[test]
fn applying_the_same_bytes_twice_changes_nothing() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        source.copy_all_memories_to(&target).await;
        let once = dump_synced_columns(&target.pool).await;

        for id in MEMORY_IDS {
            let bytes = encoded(&source, id).await;
            target
                .apply(&MemoryAggregateV1::decode(&bytes).unwrap())
                .await;
        }
        assert_eq!(dump_synced_columns(&target.pool).await, once);
    });
}

async fn descriptor_bytes(library: &Library) -> (Vec<u8>, Vec<u8>) {
    let mut conn = library.pool.acquire().await.unwrap();
    let space = read_space_descriptor(&mut conn, SPACE_ID)
        .await
        .unwrap()
        .unwrap();
    let tag = read_tag_descriptor(&mut conn, TAG_NAME)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(space.locked_tags, vec![TAG_NAME.to_string()]);
    assert_eq!(
        space.image.as_ref().unwrap().content_hash,
        hash_of("space image")
    );
    let (space_bytes, tag_bytes) = (space.encode().unwrap(), tag.encode().unwrap());
    assert_eq!(SpaceDescriptorV1::decode(&space_bytes).unwrap(), space);
    assert_eq!(TagDescriptorV1::decode(&tag_bytes).unwrap(), tag);
    (space_bytes, tag_bytes)
}

#[test]
fn descriptors_round_trip_byte_stable() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        assert_eq!(
            descriptor_bytes(&source).await,
            descriptor_bytes(&target).await
        );
    });
}

#[test]
fn derived_and_device_state_stay_out_of_the_package() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let aggregate = source.read("todo-1").await.unwrap();
        let occurrence_ids: Vec<&str> = aggregate
            .schedules
            .iter()
            .flat_map(|s| s.occurrences.iter().map(|o| o.id.as_str()))
            .collect();
        assert_eq!(occurrence_ids, ["occ-fired"]);

        let noted = source.read("note-1").await.unwrap();
        assert!(noted.signals.iter().all(|s| s.signal_type != "embedding"));
        assert_eq!(noted.signals.len(), 3);

        let bytes = String::from_utf8(aggregate.encode().unwrap()).unwrap();
        for device_state in [
            "boom",
            "\"attempts\"",
            "\"status\"",
            "storage_relpath",
            "kdf_",
        ] {
            assert!(!bytes.contains(device_state), "{device_state}");
        }
    });
}

#[test]
fn every_classified_column_has_a_value_in_the_fixture() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let mut empty = Vec::new();
        for (table, column, _) in compared_columns() {
            let sql = format!("SELECT count(*) FROM {table} WHERE \"{column}\" IS NOT NULL");
            let filled: i64 = sqlx::query_scalar(&sql)
                .fetch_one(&source.pool)
                .await
                .unwrap();
            if filled == 0 {
                empty.push(format!("{table}.{column}"));
            }
        }
        assert!(empty.is_empty(), "fixture never fills {empty:?}");
    });
}

#[test]
fn the_dump_notices_a_changed_column() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let before = dump_synced_columns(&source.pool).await;
        source
            .exec("UPDATE counter_meta SET glow_color = '#123456' WHERE memory_id = 'counter-1'")
            .await;
        assert_ne!(dump_synced_columns(&source.pool).await, before);
    });
}

#[test]
fn reading_an_unknown_memory_gives_none() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let mut conn = source.pool.acquire().await.unwrap();
        assert!(read_memory_aggregate(&mut conn, "nope")
            .await
            .unwrap()
            .is_none());
    });
}
