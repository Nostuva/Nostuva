use sqlx::SqlitePool;

pub async fn enabled(pool: &SqlitePool) -> Result<bool, String> {
    super::queue::enabled(pool).await
}

pub async fn set_enabled(pool: &SqlitePool, enabled: bool) -> Result<Vec<String>, String> {
    set_enabled_with_capture_support(pool, enabled, super::capture::platform_supports_capture())
        .await
}

pub(super) async fn set_enabled_with_capture_support(
    pool: &SqlitePool,
    enabled: bool,
    capture_supported: bool,
) -> Result<Vec<String>, String> {
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO app_meta(key,value) VALUES($1,$2) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(super::store::FETCH_ENABLED_KEY).bind(if enabled { "true" } else { "false" }).execute(&mut *transaction).await.map_err(|error| error.to_string())?;
    if enabled {
        let (fetch, capture, reason) = super::queue::generation_states(true, capture_supported);
        sqlx::query("UPDATE link_capture_jobs SET fetch_state = $1, capture_state = $2, disabled_reason = $3, attempts = 0, retry_at = NULL, last_error = NULL WHERE disabled_reason = 'privacy'")
            .bind(fetch).bind(capture).bind(reason)
            .execute(&mut *transaction).await.map_err(|error| error.to_string())?;
    }
    let ids: Vec<String> = sqlx::query_scalar("SELECT memory_id FROM link_capture_jobs")
        .fetch_all(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    Ok(ids)
}

pub(crate) async fn enabled_on(conn: &mut sqlx::SqliteConnection) -> Result<bool, sqlx::Error> {
    let value: Option<String> = sqlx::query_scalar("SELECT value FROM app_meta WHERE key = $1")
        .bind(super::store::FETCH_ENABLED_KEY)
        .fetch_optional(conn)
        .await?;
    Ok(value.as_deref() != Some("false"))
}
