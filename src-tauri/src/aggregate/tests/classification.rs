use crate::aggregate::columns::unclassified_columns_under;
use crate::aggregate::{
    unclassified_columns, Carrier, ColumnClass, TableRule, UnclassifiedColumn, SCHEMA_RULES,
};

use super::fixture::Library;

#[test]
fn every_source_column_has_a_classification() {
    tauri::async_runtime::block_on(async {
        let library = Library::empty().await;
        let mut conn = library.pool.acquire().await.unwrap();
        assert_eq!(unclassified_columns(&mut conn).await.unwrap(), vec![]);
    });
}

#[test]
fn the_memory_date_columns_travel_with_the_memory() {
    let (_, rule) = SCHEMA_RULES
        .iter()
        .find(|(table, _)| *table == "memories")
        .unwrap();
    let TableRule::Synced(columns) = rule else {
        panic!("memories must be synced");
    };
    for name in ["date_at", "date_source"] {
        let column = columns.iter().find(|c| c.name == name).unwrap();
        assert_eq!(
            column.class,
            ColumnClass::Carried(Carrier::Memory),
            "{name}"
        );
    }
}

#[test]
fn a_new_unclassified_column_fails_the_check() {
    tauri::async_runtime::block_on(async {
        let library = Library::empty().await;
        library
            .exec("ALTER TABLE memories ADD COLUMN sneaky_flag INTEGER")
            .await;
        library
            .exec("ALTER TABLE spaces ADD COLUMN sneaky_note TEXT")
            .await;
        let mut conn = library.pool.acquire().await.unwrap();
        assert_eq!(
            unclassified_columns(&mut conn).await.unwrap(),
            vec![
                UnclassifiedColumn::Column {
                    table: "memories".into(),
                    column: "sneaky_flag".into()
                },
                UnclassifiedColumn::Column {
                    table: "spaces".into(),
                    column: "sneaky_note".into()
                },
            ]
        );
    });
}

#[test]
fn a_new_unclassified_table_fails_the_check() {
    tauri::async_runtime::block_on(async {
        let library = Library::empty().await;
        library
            .exec("CREATE TABLE memory_reactions (memory_id TEXT, emoji TEXT)")
            .await;
        let mut conn = library.pool.acquire().await.unwrap();
        assert_eq!(
            unclassified_columns(&mut conn).await.unwrap(),
            vec![UnclassifiedColumn::Table("memory_reactions".into())]
        );
    });
}

#[test]
fn a_dropped_column_leaves_a_stale_rule() {
    tauri::async_runtime::block_on(async {
        let library = Library::empty().await;
        library
            .exec("ALTER TABLE counter_meta DROP COLUMN glow_color")
            .await;
        let mut conn = library.pool.acquire().await.unwrap();
        assert_eq!(
            unclassified_columns(&mut conn).await.unwrap(),
            vec![UnclassifiedColumn::StaleRule {
                table: "counter_meta".into(),
                column: "glow_color".into()
            }]
        );
    });
}

#[test]
fn a_missing_table_rule_is_reported_for_a_reduced_rule_set() {
    tauri::async_runtime::block_on(async {
        let library = Library::empty().await;
        let mut conn = library.pool.acquire().await.unwrap();
        let without_tag_meta: Vec<_> = SCHEMA_RULES
            .iter()
            .copied()
            .filter(|(table, _)| *table != "tag_meta")
            .collect();
        assert_eq!(
            unclassified_columns_under(&mut conn, &without_tag_meta)
                .await
                .unwrap(),
            vec![UnclassifiedColumn::Table("tag_meta".into())]
        );
    });
}

#[test]
fn each_synced_table_has_exactly_one_carrier() {
    for (table, rule) in SCHEMA_RULES {
        let TableRule::Synced(columns) = rule else {
            continue;
        };
        let carriers: Vec<Carrier> = columns
            .iter()
            .filter_map(|c| match c.class {
                ColumnClass::Carried(carrier) | ColumnClass::Reference(carrier) => Some(carrier),
                _ => None,
            })
            .collect();
        assert!(!carriers.is_empty(), "{table} carries nothing");
        assert!(
            carriers.iter().all(|c| *c == carriers[0]),
            "{table} mixes carriers"
        );
    }
}
