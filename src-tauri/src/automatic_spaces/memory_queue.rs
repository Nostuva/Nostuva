use super::engine;
use crate::media::embeddings::EMBEDDING_MODEL_KEY;
use sqlx::SqlitePool;

const MAX_FAILURES: i64 = 3;

pub(super) async fn process_batch(
    pool: &SqlitePool,
    spaces: &[(String, String, Option<Vec<f32>>)],
    now_ms: i64,
) -> Result<bool, String> {
    let pending: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT memory_id, revision, CASE WHEN failure_revision = revision THEN failure_count ELSE 0 END
         FROM automatic_space_memory_queue
         WHERE failure_revision IS NOT revision OR (failure_count < ? AND retry_after_ms <= ?)
         ORDER BY memory_id LIMIT 128",
    )
    .bind(MAX_FAILURES)
    .bind(now_ms)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let mut changed = false;
    for (id, revision, failures) in pending {
        match engine::recompute_memory(pool, &id, spaces, EMBEDDING_MODEL_KEY).await {
            Ok(updated) => changed |= updated,
            Err(error) => {
                let failures = failures + 1;
                let retry_after = (failures < MAX_FAILURES)
                    .then(|| now_ms.saturating_add(1_000 * (1_i64 << (failures - 1))));
                let recorded = sqlx::query(
                    "UPDATE automatic_space_memory_queue
                     SET failure_revision = ?, failure_count = ?, retry_after_ms = ?
                     WHERE memory_id = ? AND revision = ?",
                )
                .bind(revision)
                .bind(failures)
                .bind(retry_after)
                .bind(&id)
                .bind(revision)
                .execute(pool)
                .await;
                match recorded {
                    Ok(result) if result.rows_affected() > 0 && failures == MAX_FAILURES => {
                        log::warn!("Automatic space matching parked memory [{id}] after {failures} failures; a new memory change will retry it: {error}");
                    }
                    Err(record_error) => {
                        log::debug!("Could not record automatic space retry for memory [{id}]: {record_error}; recompute failed: {error}");
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automatic_spaces::query::{SavedQuery, SpaceQuery};
    use crate::search::blocks::Block;

    #[tokio::test]
    async fn a_failing_memory_backs_off_and_parks_without_blocking_later_members() {
        let root = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool(&root.path().join("library.db")).await;
        let query = SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..Default::default()
        };
        let (space, _) =
            crate::commands::spaces::automatic::save(&pool, Some("Coast".into()), query.clone())
                .await
                .unwrap();
        engine::recompute_space(&pool, &space, None).await.unwrap();
        let spaces = vec![(
            space.clone(),
            SavedQuery::new(query).encode().unwrap(),
            None,
        )];
        sqlx::raw_sql("CREATE TRIGGER poison_match BEFORE INSERT ON automatic_space_matches WHEN NEW.memory_id = 'a-poison' BEGIN SELECT RAISE(ABORT, 'unreadable memory'); END;")
            .execute(&pool).await.unwrap();
        crate::testing::insert_memory(&pool, "a-poison", Some("coast"), None).await;
        crate::testing::insert_memory(&pool, "b-healthy", Some("coast"), None).await;
        assert!(process_batch(&pool, &spaces, 0).await.unwrap());
        assert_eq!(
            engine::members(&pool, &space)
                .await
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["b-healthy"]
        );
        assert!(!process_batch(&pool, &spaces, 999).await.unwrap());
        assert_eq!(failures(&pool).await, 1);
        assert!(!process_batch(&pool, &spaces, 1_000).await.unwrap());
        assert_eq!(failures(&pool).await, 2);
        crate::testing::insert_memory(&pool, "c-healthy", Some("coast"), None).await;
        assert!(process_batch(&pool, &spaces, 2_000).await.unwrap());
        assert_eq!(failures(&pool).await, 2);
        assert!(!process_batch(&pool, &spaces, 3_000).await.unwrap());
        assert_eq!(failures(&pool).await, 3);
        crate::testing::insert_memory(&pool, "d-healthy", Some("coast"), None).await;
        assert!(process_batch(&pool, &spaces, 60_000).await.unwrap());
        assert!(!process_batch(&pool, &spaces, 120_000).await.unwrap());
        assert_eq!(failures(&pool).await, 3);
        assert_eq!(
            engine::members(&pool, &space)
                .await
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["b-healthy", "c-healthy", "d-healthy"]
        );
        sqlx::query("DROP TRIGGER poison_match")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE memories SET title = 'coast repaired' WHERE id = 'a-poison'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(process_batch(&pool, &spaces, 120_001).await.unwrap());
        assert!(engine::members(&pool, &space)
            .await
            .unwrap()
            .contains("a-poison"));
        let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM automatic_space_memory_queue")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(queued, 0);
    }

    async fn failures(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar(
            "SELECT failure_count FROM automatic_space_memory_queue WHERE memory_id = 'a-poison'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }
}
