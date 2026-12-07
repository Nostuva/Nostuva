use crate::structs::{EnrichmentJob, EnrichmentSettings, EnrichmentStats, JobType};
use sqlx::{Row, SqlitePool};

pub async fn create_jobs(
    pool: &SqlitePool,
    memory_id: &str,
    job_types: &[JobType],
) -> Result<Vec<String>, String> {
    let mut job_ids = Vec::new();
    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;

    for &job_type in job_types {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM enrichment_jobs WHERE memory_id = $1 AND job_type = $2 AND (status = 'pending' OR (status = 'running' AND NOT EXISTS (SELECT 1 FROM memories WHERE id = $1 AND type = 'link')))",
        )
        .bind(memory_id)
        .bind(job_type)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Failed to check existing jobs: {}", e))?;

        if count > 0 {
            continue;
        }

        let job_id = uuid::Uuid::new_v4().as_simple().to_string().to_lowercase();

        let priority: i32 = match job_type {
            JobType::Color => 1,
            JobType::Embedding => 3,
            JobType::Ocr => 4,
            JobType::Vlm => 5,
            JobType::VlmTagging => 7,
            JobType::Transcription => 9,
        };

        sqlx::query(
            "INSERT INTO enrichment_jobs (id, memory_id, job_type, priority) VALUES ($1, $2, $3, $4)",
        )
        .bind(&job_id)
        .bind(memory_id)
        .bind(job_type)
        .bind(priority)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to create enrichment job: {}", e))?;

        job_ids.push(job_id);
    }

    Ok(job_ids)
}

pub async fn get_jobs_by_ids(
    pool: &SqlitePool,
    job_ids: &[String],
) -> Result<Vec<EnrichmentJob>, String> {
    if job_ids.is_empty() {
        return Ok(vec![]);
    }

    let placeholders: Vec<String> = (1..=job_ids.len()).map(|i| format!("${}", i)).collect();
    let query = format!(
        "SELECT * FROM enrichment_jobs WHERE id IN ({}) ORDER BY priority ASC",
        placeholders.join(", ")
    );

    let mut q = sqlx::query_as::<_, EnrichmentJob>(&query);
    for id in job_ids {
        q = q.bind(id);
    }

    q.fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to fetch jobs by IDs: {}", e))
}

pub async fn get_pending(pool: &SqlitePool, limit: i64) -> Result<Vec<EnrichmentJob>, String> {
    sqlx::query_as::<_, EnrichmentJob>(
        "SELECT * FROM enrichment_jobs WHERE status = 'pending' ORDER BY priority ASC, created_at ASC LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to fetch pending jobs: {}", e))
}

pub async fn get_stats(pool: &SqlitePool) -> Result<EnrichmentStats, String> {
    let row = sqlx::query(
        r#"SELECT
            COALESCE(SUM(CASE WHEN status = 'pending' THEN 1 ELSE 0 END), 0) as pending,
            COALESCE(SUM(CASE WHEN status = 'running' THEN 1 ELSE 0 END), 0) as running,
            COALESCE(SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END), 0) as completed,
            COALESCE(SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END), 0) as failed,
            COUNT(*) as total
        FROM enrichment_jobs"#,
    )
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Failed to get stats: {}", e))?;

    Ok(EnrichmentStats {
        pending: row.get::<i64, _>("pending"),
        running: row.get::<i64, _>("running"),
        completed: row.get::<i64, _>("completed"),
        failed: row.get::<i64, _>("failed"),
        total: row.get::<i64, _>("total"),
    })
}

pub async fn cancel_jobs_for_memory(pool: &SqlitePool, memory_id: &str) -> Result<i64, String> {
    let result = sqlx::query(
        "UPDATE enrichment_jobs SET status = 'cancelled' WHERE memory_id = $1 AND status IN ('pending', 'running')",
    )
    .bind(memory_id)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to cancel jobs: {}", e))?;

    Ok(result.rows_affected() as i64)
}

pub async fn load_settings(pool: &SqlitePool) -> Result<EnrichmentSettings, String> {
    let row = sqlx::query("SELECT value FROM app_meta WHERE key = 'enrichment_settings'")
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("Failed to query settings: {}", e))?;

    match row {
        Some(row) => serde_json::from_str(&row.get::<String, _>("value"))
            .map_err(|e| format!("Failed to parse settings: {}", e)),
        None => Ok(EnrichmentSettings::default()),
    }
}

pub async fn store_settings(pool: &SqlitePool, settings: &EnrichmentSettings) -> Result<(), String> {
    let value =
        serde_json::to_string(settings).map_err(|e| format!("Failed to serialize settings: {}", e))?;
    sqlx::query("INSERT OR REPLACE INTO app_meta (key, value) VALUES ('enrichment_settings', $1)")
        .bind(&value)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to save settings: {}", e))?;
    Ok(())
}
