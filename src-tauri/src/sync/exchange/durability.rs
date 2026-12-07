use sqlx::SqliteConnection;

use crate::sync::protocol::ProtocolError;

const SYNCHRONOUS_FULL: i64 = 2;

pub async fn require_full_synchronous(conn: &mut SqliteConnection) -> Result<i64, ProtocolError> {
    let previous: i64 = sqlx::query_scalar("PRAGMA synchronous")
        .fetch_one(&mut *conn)
        .await?;
    set(conn, SYNCHRONOUS_FULL).await?;
    Ok(previous)
}

pub async fn restore_synchronous(
    conn: &mut SqliteConnection,
    previous: i64,
) -> Result<(), ProtocolError> {
    set(conn, previous).await
}

async fn set(conn: &mut SqliteConnection, level: i64) -> Result<(), ProtocolError> {
    sqlx::query(&format!("PRAGMA synchronous = {level}"))
        .execute(conn)
        .await?;
    Ok(())
}
