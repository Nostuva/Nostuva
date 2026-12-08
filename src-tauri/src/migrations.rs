use tauri_plugin_sql::{Migration, MigrationKind};

pub struct MigrationSpec {
    pub version: i64,
    pub description: &'static str,
    pub sql: &'static str,
}

pub const REGISTRY: &[MigrationSpec] = &[
    MigrationSpec {
        version: 1,
        description: "schema",
        sql: include_str!("../migrations/001_schema.sql"),
    },
    MigrationSpec {
        version: 2,
        description: "sync setup",
        sql: include_str!("../migrations/002_sync_setup.sql"),
    },
];

pub const LATEST_VERSION: i64 = REGISTRY[REGISTRY.len() - 1].version;
pub const OLDEST_VERSION: i64 = REGISTRY[0].version;

pub fn plugin_migrations() -> Vec<Migration> {
    REGISTRY
        .iter()
        .map(|spec| Migration {
            version: spec.version,
            description: spec.description,
            sql: spec.sql,
            kind: MigrationKind::Up,
        })
        .collect()
}

pub(crate) fn sqlx_migrator(specs: &[MigrationSpec]) -> sqlx::migrate::Migrator {
    sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            specs
                .iter()
                .map(|spec| {
                    sqlx::migrate::Migration::new(
                        spec.version,
                        spec.description.into(),
                        sqlx::migrate::MigrationType::Simple,
                        spec.sql.into(),
                        false,
                    )
                })
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    }
}

#[cfg(test)]
mod upgrade_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn migration_files() -> Vec<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".sql"))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn versions_are_contiguous() {
        let expected: Vec<i64> = (1..=REGISTRY.len() as i64).collect();
        let registered: Vec<i64> = REGISTRY.iter().map(|spec| spec.version).collect();
        assert_eq!(registered, expected);
        assert_eq!(LATEST_VERSION, REGISTRY.len() as i64);
        assert_eq!(plugin_migrations().len(), REGISTRY.len());
    }

    #[test]
    fn every_migration_file_is_registered_under_its_own_number() {
        let files = migration_files();
        assert_eq!(files.len(), REGISTRY.len());
        for (file, spec) in files.iter().zip(REGISTRY) {
            let (number, _) = file.split_once('_').unwrap();
            assert_eq!(number.parse::<i64>().unwrap(), spec.version, "{file}");
            let on_disk = fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("migrations")
                    .join(file),
            )
            .unwrap();
            assert_eq!(on_disk, spec.sql, "{file}");
        }
    }

    // Mirrors tauri-plugin-sql's private `MigrationList::resolve`, through its public kind conversion.
    fn as_the_plugin_resolves_them() -> Vec<sqlx::migrate::Migration> {
        plugin_migrations()
            .into_iter()
            .map(|migration| {
                assert!(
                    matches!(migration.kind, MigrationKind::Up),
                    "the plugin skips {}",
                    migration.version
                );
                sqlx::migrate::Migration::new(
                    migration.version,
                    migration.description.into(),
                    migration.kind.into(),
                    migration.sql.into(),
                    false,
                )
            })
            .collect()
    }

    #[test]
    fn the_app_and_the_backup_paths_record_the_same_migration_history() {
        fn history(migrations: &[sqlx::migrate::Migration]) -> Vec<(i64, Vec<u8>)> {
            migrations
                .iter()
                .map(|migration| (migration.version, migration.checksum.to_vec()))
                .collect()
        }
        let app = history(&as_the_plugin_resolves_them());
        let backup = history(&sqlx_migrator(REGISTRY).migrations);
        assert_eq!(app.len(), REGISTRY.len());
        assert_eq!(app, backup);
    }

    #[tokio::test]
    async fn fresh_schema_keeps_link_capture_search_and_automatic_membership_consistent() {
        let root = tempfile::tempdir().unwrap();
        let pool = crate::testing::open_pool(&root.path().join("links.db")).await;
        sqlx_migrator(REGISTRY).run(&pool).await.unwrap();
        let link = crate::links::store::create(
            &pool,
            crate::links::model::CreateLinkInput {
                url: "https://example.com/page".into(),
                request_id: Some("fresh-library".into()),
                space_id: None,
            },
        )
        .await
        .unwrap();
        let payload = serde_json::to_string(&crate::links::model::LinkDetails {
            readable_text: "A coast described by the page".into(),
            ..Default::default()
        })
        .unwrap();
        sqlx::query("UPDATE memories SET payload_json = ? WHERE id = ?")
            .bind(&payload)
            .bind(&link.memory_id)
            .execute(&pool)
            .await
            .unwrap();
        let history: Vec<(i64, Vec<u8>)> =
            sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations ORDER BY version")
                .fetch_all(&pool)
                .await
                .unwrap();
        let generation: String = sqlx::query_scalar(
            "SELECT capture_generation FROM link_capture_jobs WHERE memory_id = ?",
        )
        .bind(&link.memory_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx_migrator(REGISTRY).run(&pool).await.unwrap();
        let retained: Vec<(i64, Vec<u8>)> =
            sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations ORDER BY version")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(history, retained);
        assert_eq!(
            crate::links::store::get(&pool, &link.memory_id)
                .await
                .unwrap()
                .details
                .readable_text,
            "A coast described by the page"
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                "SELECT capture_generation FROM link_capture_jobs WHERE memory_id = ?"
            )
            .bind(&link.memory_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
            generation
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                "SELECT memory_id FROM link_creation_receipts WHERE request_id = 'fresh-library'"
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            link.memory_id
        );
        let (space, _) = crate::commands::spaces::automatic::save(
            &pool,
            Some("Coast".into()),
            crate::automatic_spaces::query::SpaceQuery {
                blocks: vec![crate::search::blocks::Block::word("coast")],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        crate::automatic_spaces::engine::recompute_space(&pool, &space, None)
            .await
            .unwrap();
        assert!(crate::automatic_spaces::engine::members(&pool, &space)
            .await
            .unwrap()
            .contains(&link.memory_id));
    }

    #[tokio::test]
    async fn fresh_shared_membership_starts_visible_and_hiding_either_space_hides_the_memory() {
        let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
        crate::testing::insert_memory(&pool, "shared", Some("Shared note"), Some("Kept body"))
            .await;
        sqlx::raw_sql("INSERT INTO spaces(id,slug) VALUES ('one','one'),('two','two');
            INSERT INTO space_memories(space_id,memory_id) VALUES ('one','shared'),('two','shared');")
            .execute(&pool).await.unwrap();
        let defaults: Vec<i64> = sqlx::query_scalar("SELECT hide_from_dashboard FROM spaces")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(defaults, [0, 0]);
        let membership: Vec<(String, i64)> =
            sqlx::query_as("SELECT memory_id, COUNT(*) FROM space_memories GROUP BY memory_id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(membership.len(), 1);
        assert_eq!(membership[0].1, 2);
        let space: String = sqlx::query_scalar("SELECT id FROM spaces ORDER BY id LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        crate::commands::spaces::dashboard::set_visibility(&pool, &space, true)
            .await
            .unwrap();
        assert_eq!(
            crate::commands::spaces::dashboard::hidden_memory_ids(&pool)
                .await
                .unwrap(),
            [membership[0].0.clone()]
        );
        let check: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(check, "ok");
        let fk = sqlx::query("PRAGMA foreign_key_check")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert!(fk.is_empty());
    }

    #[tokio::test]
    async fn fresh_pdf_annotations_survive_reopen_and_capture_attachment_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reopened.db");
        let initial = crate::testing::open_pool(&path).await;
        sqlx_migrator(REGISTRY).run(&initial).await.unwrap();
        sqlx::raw_sql("INSERT INTO memories (id, type, title, body) VALUES ('kept', 'document', 'Kept PDF', 'Kept body');
            INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('original', 'original-hash', 'application/pdf', 100, 'original.pdf'), ('layer', 'layer-hash', 'application/vnd.nostuva.pdf-annotations+json', 20, 'layer.json');
            INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('kept', 'original');")
            .execute(&initial).await.unwrap();
        initial.close().await;
        let reopened = crate::testing::open_pool(&path).await;
        sqlx_migrator(REGISTRY).run(&reopened).await.unwrap();
        let kept: (String, String, i64) = sqlx::query_as("SELECT title, body, (SELECT SUM(byte_size) FROM attachments) FROM memories WHERE id = 'kept'")
            .fetch_one(&reopened).await.unwrap();
        assert_eq!(kept, ("Kept PDF".into(), "Kept body".into(), 120));
        let fresh = crate::testing::open_pool(&dir.path().join("fresh.db")).await;
        sqlx_migrator(REGISTRY).run(&fresh).await.unwrap();
        let schema = "SELECT type, name, tbl_name, sql FROM sqlite_schema ORDER BY type, name";
        type SchemaRow = (String, String, String, Option<String>);
        let actual: Vec<SchemaRow> = sqlx::query_as(schema).fetch_all(&reopened).await.unwrap();
        let expected: Vec<SchemaRow> = sqlx::query_as(schema).fetch_all(&fresh).await.unwrap();
        assert_eq!(actual, expected);
        sqlx::raw_sql(
            "INSERT INTO memory_pdf_annotations VALUES ('kept', 'original', 'layer');
            UPDATE sync_resource_versions SET committed_revision = local_revision;
            UPDATE attachments SET byte_size = 21 WHERE id = 'layer';",
        )
        .execute(&reopened)
        .await
        .unwrap();
        let dirty: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_resource_versions WHERE is_dirty = 1 AND resource_kind = 'memory' AND resource_id = 'kept'")
            .fetch_one(&reopened).await.unwrap();
        assert_eq!(dirty, 1);
        let foreign_keys: Vec<sqlx::sqlite::SqliteRow> = sqlx::query("PRAGMA foreign_key_check")
            .fetch_all(&reopened)
            .await
            .unwrap();
        assert!(foreign_keys.is_empty());
    }

    #[tokio::test]
    async fn a_fresh_schema_seeds_system_tags_and_the_library_clock_once() {
        let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
        let tags: Vec<(String, String)> =
            sqlx::query_as("SELECT tag_key, system_behavior FROM tag_meta ORDER BY tag_key")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            tags,
            [
                ("reminder".into(), "reminder".into()),
                ("todo".into(), "todo".into())
            ]
        );
        let dirty: Vec<(String, i64, i64)> = sqlx::query_as("SELECT resource_id, local_revision, committed_revision FROM sync_resource_versions WHERE resource_kind = 'tag' ORDER BY resource_id")
            .fetch_all(&pool).await.unwrap();
        assert_eq!(dirty, [("reminder".into(), 1, 0), ("todo".into(), 1, 0)]);
        let clock: Vec<(i64, i64)> =
            sqlx::query_as("SELECT singleton,revision FROM automatic_space_library_clock")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(clock, [(1, 0)]);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM automatic_space_pending_receives")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
    }
}
