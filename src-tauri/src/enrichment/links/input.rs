use std::path::{Path, PathBuf};

use sqlx::{Row, SqliteConnection, SqlitePool};

use crate::links::model::{LinkDetails, ScreenshotRole};
use crate::media::document_tokens::{DocumentInput, TextPriority};

pub(super) struct Snapshot {
    pub memory_id: String,
    pub source_url: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub body: Option<String>,
    pub payload_json: Option<String>,
    pub details: LinkDetails,
    pub text_signals: Vec<(String, String)>,
}

pub(super) struct ImageInput {
    pub role: Option<ScreenshotRole>,
    pub content_hash: String,
    pub path: PathBuf,
}

pub(super) async fn load(pool: &SqlitePool, memory_id: &str) -> Result<Option<Snapshot>, String> {
    let mut conn = pool.acquire().await.map_err(|error| error.to_string())?;
    load_on(&mut conn, memory_id).await
}

async fn load_on(conn: &mut SqliteConnection, memory_id: &str) -> Result<Option<Snapshot>, String> {
    crate::vault_locks::ensure_memory_open(&mut *conn, memory_id).await?;
    let row = sqlx::query("SELECT source_url, title, description, body, payload_json FROM memories WHERE id = $1 AND type = 'link' AND deleted_at IS NULL")
        .bind(memory_id).fetch_optional(&mut *conn).await.map_err(|error| error.to_string())?;
    let Some(row) = row else {
        return Ok(None);
    };
    let payload_json: Option<String> = row.get("payload_json");
    let details = payload_json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| "Invalid link details for analysis")?
        .unwrap_or_default();
    let text_signals = sqlx::query_as("SELECT id, data_json FROM memory_signals WHERE memory_id = $1 AND signal_type IN ('ocr', 'caption') ORDER BY id")
        .bind(memory_id).fetch_all(conn).await.map_err(|error| error.to_string())?;
    Ok(Some(Snapshot {
        memory_id: memory_id.to_string(),
        source_url: row.get("source_url"),
        title: row.get("title"),
        description: row.get("description"),
        body: row.get("body"),
        payload_json,
        details,
        text_signals,
    }))
}

impl Snapshot {
    pub async fn matches_images(&self, conn: &mut SqliteConnection) -> Result<bool, String> {
        let Some(current) = load_on(conn, &self.memory_id).await? else {
            return Ok(false);
        };
        Ok(self.source_url == current.source_url
            && self.details.screenshots == current.details.screenshots)
    }

    pub fn text_fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let input = serde_json::to_vec(&(
            &self.title,
            &self.description,
            &self.body,
            &self.details.title,
            &self.details.description,
            &self.details.readable_text,
            &self.text_signals,
        ))
        .unwrap_or_default();
        hex::encode(Sha256::digest(input))
    }

    pub async fn matches(&self, conn: &mut SqliteConnection) -> Result<bool, String> {
        let Some(current) = load_on(conn, &self.memory_id).await? else {
            return Ok(false);
        };
        Ok(self.source_url == current.source_url
            && self.title == current.title
            && self.description == current.description
            && self.body == current.body
            && self.payload_json == current.payload_json
            && self.text_signals == current.text_signals)
    }

    pub fn page_sources(&self) -> Vec<DocumentInput> {
        let heading = [
            self.details.title.as_deref().unwrap_or(""),
            self.details.description.as_deref().unwrap_or(""),
            "",
        ]
        .join("\n");
        [
            DocumentInput::whole(
                crate::media::document_text(self.title.as_deref(), self.body.as_deref()),
                TextPriority::User,
            ),
            DocumentInput::whole(
                self.description.clone().unwrap_or_default(),
                TextPriority::User,
            ),
            DocumentInput {
                text: format!("{heading}{}", self.details.readable_text),
                leading_bytes: heading.len(),
                priority: TextPriority::PageHeading,
            },
        ]
        .into_iter()
        .filter(|input| !input.text.trim().is_empty())
        .collect()
    }

    pub async fn images(
        &self,
        pool: &SqlitePool,
        directory: &Path,
        include_main: bool,
    ) -> Result<Option<Vec<ImageInput>>, String> {
        let mut references = Vec::new();
        if include_main {
            if let Some(image) = &self.details.main_image {
                references.push((None, image.content_hash.as_str()));
            }
        }
        for image in &self.details.screenshots {
            references.push((Some(image.role), image.content_hash.as_str()));
        }
        let mut images = Vec::new();
        for (role, hash) in references {
            let path: Option<String> = sqlx::query_scalar("SELECT a.storage_relpath FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id WHERE ma.memory_id = $1 AND a.content_hash = $2 AND a.mime_type LIKE 'image/%' AND a.mime_type NOT LIKE '%svg%' AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = a.id)")
                .bind(&self.memory_id).bind(hash).fetch_optional(pool).await.map_err(|error| error.to_string())?;
            let Some(path) = path else {
                if role.is_none() {
                    continue;
                }
                return Ok(None);
            };
            let path = crate::sync::exchange::resolve_attachment_path(directory, &path)
                .map_err(|error| error.to_string())?;
            if !path.is_file() {
                if role.is_none() {
                    continue;
                }
                return Ok(None);
            }
            images.push(ImageInput {
                role,
                content_hash: hash.to_string(),
                path,
            });
        }
        Ok(Some(images))
    }
}

pub(super) fn role_name(role: ScreenshotRole) -> &'static str {
    match role {
        ScreenshotRole::Phone => "phone",
        ScreenshotRole::Desktop => "desktop",
    }
}
