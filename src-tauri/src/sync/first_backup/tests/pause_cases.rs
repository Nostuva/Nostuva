use std::time::Duration;

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};

use super::fixture::Library;
use crate::sync::first_backup::pause::WriterPause;

async fn try_write(library: &Library) -> Result<(), sqlx::Error> {
    let mut other = SqliteConnectOptions::new()
        .filename(&library.db_path)
        .busy_timeout(Duration::from_millis(100))
        .connect()
        .await
        .unwrap();
    let result = sqlx::query("INSERT INTO memories (id, type) VALUES ('late', 'note')")
        .execute(&mut other)
        .await
        .map(drop);
    other.close().await.unwrap();
    result
}

#[tokio::test]
async fn writers_are_blocked_while_paused_and_resume_on_release() {
    let library = Library::new().await;

    let pause = WriterPause::acquire(&library.db_path, Duration::from_secs(1))
        .await
        .unwrap();
    let blocked = try_write(&library).await.unwrap_err().to_string();
    pause.release().await;

    assert!(blocked.contains("locked"));
    try_write(&library).await.unwrap();
}

#[tokio::test]
async fn a_pause_cannot_start_while_another_writer_holds_the_database() {
    let library = Library::new().await;
    let mut writer = library.pool.begin().await.unwrap();
    sqlx::query("INSERT INTO memories (id, type) VALUES ('busy', 'note')")
        .execute(&mut *writer)
        .await
        .unwrap();

    let attempt = WriterPause::acquire(&library.db_path, Duration::from_millis(100)).await;

    assert!(attempt.is_err());
    writer.rollback().await.unwrap();
}

#[tokio::test]
async fn the_database_stays_readable_through_the_pause() {
    let library = Library::new().await;
    let pause = WriterPause::acquire(&library.db_path, Duration::from_secs(1))
        .await
        .unwrap();

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories")
        .fetch_one(&library.pool)
        .await
        .unwrap();

    pause.release().await;
    assert_eq!(count, 1);
}
