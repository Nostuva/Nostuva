use std::sync::Arc;

use sqlx::SqlitePool;
use zeroize::Zeroizing;

use super::error::{SessionError, SessionResult};
use super::load_sealed::load_sealed;
use super::projection::Projection;
use super::session::{Session, Sessions};
use crate::vault::{get_descriptor, SpaceId, SpaceKeyDescriptor, UnlockedSpace};

pub async fn unlock_with_password(
    sessions: &Sessions,
    pool: &SqlitePool,
    password: &str,
) -> SessionResult<Option<Arc<Session>>> {
    for descriptor in descriptors(pool).await? {
        match open(pool, descriptor, password).await {
            Ok(session) => return Ok(Some(sessions.install(session))),
            Err(SessionError::WrongPassword | SessionError::UnknownSpace) => continue,
            Err(other) => return Err(other),
        }
    }
    Ok(None)
}

pub async fn retired_with_password(
    pool: &SqlitePool,
    password: &str,
) -> SessionResult<Vec<Arc<UnlockedSpace>>> {
    let mut retired = Vec::new();
    for descriptor in descriptors(pool).await? {
        let Ok(unlocked) = unwrap_key(descriptor, password).await else {
            continue;
        };
        let mut conn = pool.acquire().await?;
        if super::latest_profile(&mut conn, &unlocked)
            .await
            .is_ok_and(|profile| profile.retired)
        {
            retired.push(Arc::new(unlocked));
        }
    }
    Ok(retired)
}

pub async fn retired_key(
    pool: &SqlitePool,
    space_id: &str,
    password: &str,
) -> SessionResult<Arc<UnlockedSpace>> {
    let descriptor = descriptor_of(pool, space_id).await?;
    let unlocked = unwrap_key(descriptor, password).await?;
    let mut conn = pool.acquire().await?;
    if !super::latest_profile(&mut conn, &unlocked).await?.retired {
        return Err(SessionError::UnknownSpace);
    }
    Ok(Arc::new(unlocked))
}

pub async fn unlock_space(
    sessions: &Sessions,
    pool: &SqlitePool,
    space_id: &str,
    password: &str,
) -> SessionResult<Arc<Session>> {
    let descriptor = descriptor_of(pool, space_id).await?;
    let session = open(pool, descriptor, password).await?;
    Ok(sessions.install(session))
}

pub async fn unlock_key_only(
    pool: &SqlitePool,
    space_id: &str,
    password: &str,
) -> SessionResult<Arc<UnlockedSpace>> {
    let descriptor = descriptor_of(pool, space_id).await?;
    let unlocked = unwrap_key(descriptor, password).await?;
    let mut conn = pool.acquire().await?;
    if super::latest_profile(&mut conn, &unlocked).await?.retired {
        return Err(SessionError::UnknownSpace);
    }
    Ok(Arc::new(unlocked))
}

async fn descriptor_of(pool: &SqlitePool, space_id: &str) -> SessionResult<SpaceKeyDescriptor> {
    descriptors(pool)
        .await?
        .into_iter()
        .find(|descriptor| descriptor.space_id().to_hex() == space_id)
        .ok_or(SessionError::UnknownSpace)
}

async fn descriptors(pool: &SqlitePool) -> SessionResult<Vec<SpaceKeyDescriptor>> {
    let mut conn = pool.acquire().await?;
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT space_id FROM vault_spaces ORDER BY space_id")
            .fetch_all(&mut *conn)
            .await?;
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(descriptor) = get_descriptor(&mut conn, SpaceId::parse(&id)?).await? {
            found.push(descriptor);
        }
    }
    Ok(found)
}

async fn unwrap_key(
    descriptor: SpaceKeyDescriptor,
    password: &str,
) -> SessionResult<UnlockedSpace> {
    let password = Zeroizing::new(password.to_string());
    Ok(
        tokio::task::spawn_blocking(move || descriptor.unlock(&password))
            .await
            .map_err(|e| SessionError::Files(e.to_string()))??,
    )
}

async fn open(
    pool: &SqlitePool,
    descriptor: SpaceKeyDescriptor,
    password: &str,
) -> SessionResult<Session> {
    let unlocked = unwrap_key(descriptor, password).await?;
    let mut conn = pool.acquire().await?;
    let (input, media) = load_sealed(&mut conn, &unlocked).await?;
    Ok(Session::new(
        Arc::new(unlocked),
        Projection::build(input),
        media,
    ))
}
