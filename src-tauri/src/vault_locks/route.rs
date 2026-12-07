use std::sync::Arc;

use sqlx::SqlitePool;

use super::guard::open_session_for;
use crate::vault_session::{Session, Sessions};

pub enum Route {
    Plain,
    Vault {
        session: Arc<Session>,
        media_id: String,
    },
    Locked,
}

pub async fn route_attachment(
    pool: &SqlitePool,
    sessions: &Sessions,
    attachment_id: &str,
    thumbnail: bool,
) -> Result<Route, sqlx::Error> {
    if let Some(session) = sessions.session_for_media(attachment_id) {
        return Ok(Route::Vault {
            session,
            media_id: attachment_id.to_string(),
        });
    }
    let holds: Vec<(String, String)> = sqlx::query_as(
        "SELECT h.vault_space_id, a.content_hash
           FROM held_attachments h JOIN attachments a ON a.id = h.attachment_id
          WHERE h.attachment_id = $1
          ORDER BY h.vault_space_id",
    )
    .bind(attachment_id)
    .fetch_all(pool)
    .await?;
    if holds.is_empty() {
        return Ok(Route::Plain);
    }
    let opened = holds.iter().find_map(|(vault_space_id, content_hash)| {
        let session = open_session_for(sessions, vault_space_id)?;
        let media_id = session.media_id_for(content_hash, thumbnail)?;
        Some(Route::Vault { session, media_id })
    });
    Ok(opened.unwrap_or(Route::Locked))
}
