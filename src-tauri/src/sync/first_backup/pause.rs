use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, SqliteConnection};

use super::error::FirstBackupError;

pub struct WriterPause {
    connection: SqliteConnection,
}

impl WriterPause {
    pub async fn acquire(db_path: &Path, wait: Duration) -> Result<Self, FirstBackupError> {
        let mut connection = SqliteConnectOptions::new()
            .filename(db_path)
            .busy_timeout(wait)
            .connect()
            .await
            .map_err(|e| FirstBackupError::Archive(format!("could not open the database: {e}")))?;
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut connection)
            .await
            .map_err(|e| {
                FirstBackupError::Archive(format!("other writes did not stop in time: {e}"))
            })?;
        Ok(Self { connection })
    }

    pub async fn release(mut self) {
        let _ = sqlx::query("ROLLBACK").execute(&mut self.connection).await;
        let _ = self.connection.close().await;
    }
}
