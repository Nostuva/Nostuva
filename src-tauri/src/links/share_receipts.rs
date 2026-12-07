use sqlx::SqlitePool;

pub async fn committed(pool: &SqlitePool, request_id: &str, url: &str) -> Result<bool, String> {
    let canonical_url = super::validation::page_url(url)?.to_string();
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM link_creation_receipts WHERE request_id = $1 AND space_id IS NULL AND (source_url = $2 OR source_url = ''))")
        .bind(request_id)
        .bind(canonical_url)
        .fetch_one(pool)
        .await
        .map_err(|error| format!("Could not check the shared-link receipt: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::{model::CreateLinkInput, store};

    #[tokio::test]
    async fn committed_receipts_remain_local_during_real_exchange() {
        use crate::sync::exchange::tests::fixture::{pull_between, Peer};

        let sender = Peer::new("receipt-sender").await;
        let receiver = Peer::new("receipt-receiver").await;
        let request = "local-share-request";
        let url = "https://example.com/shared-link";
        let memory = store::create(
            sender.pool(),
            CreateLinkInput {
                url: url.into(),
                request_id: Some(request.into()),
                space_id: None,
            },
        )
        .await
        .unwrap();
        assert!(committed(sender.pool(), request, url).await.unwrap());
        assert_eq!(
            sender
                .count("SELECT count(*) FROM link_creation_receipts")
                .await,
            1
        );
        assert!(pull_between(&receiver, &sender)
            .await
            .unwrap()
            .is_complete());
        assert_eq!(
            receiver
                .count("SELECT count(*) FROM link_creation_receipts")
                .await,
            0
        );
        assert_eq!(
            receiver
                .count("SELECT count(*) FROM link_capture_jobs")
                .await,
            0
        );
        assert!(!committed(receiver.pool(), request, url).await.unwrap());
        let bytes = sender.aggregate_bytes(&memory.memory_id).await.unwrap();
        assert_eq!(
            Some(bytes.clone()),
            receiver.aggregate_bytes(&memory.memory_id).await
        );
        assert!(!bytes
            .windows(request.len())
            .any(|value| value == request.as_bytes()));
    }

    #[tokio::test]
    async fn canonical_receipt_remains_acknowledgeable_when_its_memory_is_deleted() {
        let pool = crate::testing::open_pool(std::path::Path::new(":memory:")).await;
        crate::testing::apply_migrations(&pool).await;
        for url in ["https://example.com", "HTTPS://EXAMPLE.COM:443"] {
            let request_id = uuid::Uuid::new_v4().to_string();
            let input = || CreateLinkInput {
                url: url.into(),
                request_id: Some(request_id.clone()),
                space_id: None,
            };
            let memory = store::create(&pool, input()).await.unwrap();
            sqlx::query("UPDATE memories SET deleted_at = 1 WHERE id = $1")
                .bind(&memory.memory_id)
                .execute(&pool)
                .await
                .unwrap();
            assert!(store::create(&pool, input()).await.is_err());
            assert!(committed(&pool, &request_id, url).await.unwrap());
            assert!(!committed(&pool, &request_id, "https://different.example/")
                .await
                .unwrap());
            assert!(!committed(&pool, "different-share", url).await.unwrap());
            let deleted: Option<i64> =
                sqlx::query_scalar("SELECT deleted_at FROM memories WHERE id = $1")
                    .bind(&memory.memory_id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(deleted, Some(1));
        }
    }
}
