use std::sync::Arc;

use sqlx::SqliteExecutor;

use crate::vault_session::{Session, Sessions};

pub const LOCKED_MESSAGE: &str = "This plain file needs repair after an older preview. Unlock the space containing its protected copy once to restore it.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lock {
    Open,
    Sealed { vault_space_id: String },
}

impl Lock {
    pub fn is_locked(&self) -> bool {
        matches!(self, Lock::Sealed { .. })
    }
}

pub fn open_session_for(sessions: &Sessions, vault_space_id: &str) -> Option<Arc<Session>> {
    sessions
        .get(vault_space_id, None)
        .ok()
        .filter(|session| session.is_open())
}

pub async fn attachment_lock<'e>(
    executor: impl SqliteExecutor<'e>,
    attachment_id: &str,
) -> Result<Lock, sqlx::Error> {
    let held: Option<String> = sqlx::query_scalar(
        "SELECT vault_space_id FROM held_attachments WHERE attachment_id = $1
              ORDER BY vault_space_id LIMIT 1",
    )
    .bind(attachment_id)
    .fetch_optional(executor)
    .await?;
    Ok(held.map_or(Lock::Open, |vault_space_id| Lock::Sealed { vault_space_id }))
}

pub async fn hash_lock<'e>(
    executor: impl SqliteExecutor<'e>,
    content_hash: &str,
) -> Result<Lock, sqlx::Error> {
    let held: Option<String> = sqlx::query_scalar(
        "SELECT h.vault_space_id FROM held_attachments h
           JOIN attachments a ON a.id = h.attachment_id
          WHERE a.content_hash = $1
          ORDER BY h.vault_space_id LIMIT 1",
    )
    .bind(content_hash)
    .fetch_optional(executor)
    .await?;
    Ok(held.map_or(Lock::Open, |vault_space_id| Lock::Sealed { vault_space_id }))
}

pub fn held_inside_memory(held: &str, memory_id: &str) -> String {
    format!(
        "(EXISTS (SELECT 1 FROM memory_attachments ma
                   WHERE ma.memory_id = {memory_id} AND ma.attachment_id = {held}.attachment_id)
          OR EXISTS (SELECT 1 FROM voice_meta v
                      WHERE v.memory_id = {memory_id} AND v.attachment_id = {held}.attachment_id)
          OR EXISTS (SELECT 1 FROM memory_pdf_annotations p WHERE p.memory_id = {memory_id} AND p.layer_attachment_id = {held}.attachment_id)
          OR EXISTS (SELECT 1 FROM memories held_m
                      WHERE held_m.id = {memory_id} AND held_m.body IS NOT NULL
                        AND instr(held_m.body, {held}.attachment_id) > 0))"
    )
}

pub fn memory_shows_held_sql(memory_id: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM held_attachments hh WHERE {})",
        held_inside_memory("hh", memory_id)
    )
}

pub async fn memory_lock<'e>(
    executor: impl SqliteExecutor<'e>,
    memory_id: &str,
) -> Result<Lock, sqlx::Error> {
    let held: Option<String> = sqlx::query_scalar(&format!(
        "SELECT h.vault_space_id FROM held_attachments h WHERE {} ORDER BY h.vault_space_id LIMIT 1",
        held_inside_memory("h", "$1")
    ))
    .bind(memory_id)
    .fetch_optional(executor)
    .await?;
    Ok(held.map_or(Lock::Open, |vault_space_id| Lock::Sealed { vault_space_id }))
}

pub async fn is_sealed_resource<'e>(
    executor: impl SqliteExecutor<'e>,
    resource: &crate::sync::capture::ResourceRef,
) -> Result<bool, sqlx::Error> {
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM sealed_resources WHERE resource_kind = $1 AND resource_digest = $2",
    )
    .bind(resource.kind.as_str())
    .bind(super::hold::sealed_digest(
        resource.kind.as_str(),
        &resource.id,
    ))
    .fetch_optional(executor)
    .await?;
    Ok(found.is_some())
}

pub async fn ensure_attachment_open<'e>(
    executor: impl SqliteExecutor<'e>,
    attachment_id: &str,
) -> Result<(), String> {
    match attachment_lock(executor, attachment_id).await {
        Ok(Lock::Open) => Ok(()),
        Ok(Lock::Sealed { .. }) => Err(LOCKED_MESSAGE.to_string()),
        Err(error) => Err(format!("Failed to check the lock on attachment: {error}")),
    }
}

pub async fn ensure_memory_open<'e>(
    executor: impl SqliteExecutor<'e>,
    memory_id: &str,
) -> Result<(), String> {
    match memory_lock(executor, memory_id).await {
        Ok(Lock::Open) => Ok(()),
        Ok(Lock::Sealed { .. }) => Err(LOCKED_MESSAGE.to_string()),
        Err(error) => Err(format!("Failed to check the lock on memory: {error}")),
    }
}

pub async fn has_plain_reference<'e>(
    executor: impl SqliteExecutor<'e>,
    attachment_id: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM memory_pdf_annotations WHERE layer_attachment_id = $1)
         OR EXISTS (SELECT 1 FROM memory_attachments WHERE attachment_id = $1)
         OR EXISTS (SELECT 1 FROM voice_meta WHERE attachment_id = $1)
         OR EXISTS (SELECT 1 FROM spaces WHERE image_attachment_id = $1)
         OR EXISTS (SELECT 1 FROM memories WHERE body IS NOT NULL AND instr(body, $1) > 0)",
    )
    .bind(attachment_id)
    .fetch_one(executor)
    .await
}
