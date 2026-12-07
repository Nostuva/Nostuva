use std::collections::BTreeSet;

use serde::Serialize;
use sqlx::SqliteConnection;

use super::{ProtectError, ProtectResult};

#[derive(Debug, Clone, Serialize)]
pub struct ProtectionConflict {
    pub memory_id: String,
    pub title: String,
}

pub async fn external_history_ids(
    conn: &mut SqliteConnection,
    space_id: &str,
    owned: &[String],
) -> ProtectResult<Vec<String>> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT memory_id FROM space_memory_removals WHERE space_id = ?1
         UNION SELECT v.resource_id FROM sync_versions v JOIN sync_version_payloads p USING(version_id)
         WHERE v.resource_kind = 'memory' AND EXISTS (
           SELECT 1 FROM json_each(CASE WHEN json_valid(CAST(p.payload AS TEXT))
             THEN CAST(p.payload AS TEXT) ELSE '{}' END, '$.body') part,
             json_each(CASE WHEN part.key IN ('space_removals', 'space_memberships', 'space_layouts')
               THEN part.value ELSE '[]' END) membership
           WHERE json_extract(membership.value, '$.space_id') = ?1)
         ORDER BY 1",
    ).bind(space_id).fetch_all(&mut *conn).await?;
    Ok(ids.into_iter().filter(|id| !owned.contains(id)).collect())
}

pub async fn require_resolved(
    conn: &mut SqliteConnection,
    affected: &[String],
) -> ProtectResult<()> {
    let open: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT DISTINCT c.resource_id, m.title, m.body FROM sync_conflicts c
         LEFT JOIN memories m ON m.id = c.resource_id
         WHERE c.resource_kind = 'memory' AND c.status = 'open' ORDER BY c.resource_id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let affected: BTreeSet<_> = affected.iter().collect();
    let conflicts: Vec<_> = open
        .into_iter()
        .filter(|(id, _, _)| affected.contains(id))
        .map(|(id, title, body)| {
            let title = title
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| {
                    let text = crate::vault_session::plain_text_of_body(
                        body.as_deref().unwrap_or_default(),
                    );
                    if text.trim().is_empty() {
                        "Untitled memory".into()
                    } else {
                        text.chars().take(80).collect()
                    }
                });
            ProtectionConflict {
                memory_id: id,
                title,
            }
        })
        .collect();
    if conflicts.is_empty() {
        Ok(())
    } else {
        Err(ProtectError::Conflicts(conflicts))
    }
}
