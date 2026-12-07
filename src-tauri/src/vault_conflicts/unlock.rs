use sqlx::{SqliteConnection, SqlitePool};

use super::scan::{scan_space, ScanReport};
use crate::sync::resolution::ResolutionResult;
use crate::sync::versions::DeviceId;
use crate::vault::UnlockedSpace;
use crate::vault_session::{load_sealed, Projection, Session, SessionError, Sessions};

pub async fn detect_on_unlock(
    pool: &SqlitePool,
    device: &DeviceId,
    session: &Session,
) -> ResolutionResult<ScanReport> {
    let key = session.key();
    let mut conn = pool.acquire().await?;
    scan_in_transaction(&mut conn, &key, device).await
}

pub async fn refresh_unlocked(
    pool: &SqlitePool,
    device: &DeviceId,
    sessions: &Sessions,
) -> ResolutionResult<usize> {
    refresh_unlocked_reporting(pool, device, sessions)
        .await
        .map(|refreshed| refreshed.spaces)
}

pub struct Refreshed {
    pub spaces: usize,
    pub retired: Vec<std::sync::Arc<UnlockedSpace>>,
}

pub async fn refresh_unlocked_reporting(
    pool: &SqlitePool,
    device: &DeviceId,
    sessions: &Sessions,
) -> ResolutionResult<Refreshed> {
    let mut refreshed = Refreshed {
        spaces: 0,
        retired: Vec::new(),
    };
    for session in sessions.all() {
        let key = session.key();
        let space_id = key.space_id().to_hex();
        let serialized = session.serialize_writes().await;
        if !session.is_open() {
            continue;
        }
        let mut conn = pool.acquire().await?;
        scan_in_transaction(&mut conn, &key, device).await?;
        match load_sealed(&mut conn, &key).await {
            Ok((input, media)) => {
                let _ = sessions.advance(session.successor(Projection::build(input), media));
                refreshed.spaces += 1;
            }
            Err(SessionError::UnknownSpace) => {
                drop(serialized);
                sessions.release_if_current(&space_id, Some(session.epoch));
                refreshed.retired.push(key);
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(refreshed)
}

async fn scan_in_transaction(
    conn: &mut SqliteConnection,
    key: &UnlockedSpace,
    device: &DeviceId,
) -> ResolutionResult<ScanReport> {
    sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await?;
    match scan_space(conn, key, device).await {
        Ok(report) => {
            sqlx::query("COMMIT").execute(&mut *conn).await?;
            Ok(report)
        }
        Err(error) => {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
            Err(error)
        }
    }
}
