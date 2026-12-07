use std::collections::HashSet;

use serde_json::Value;
use sqlx::SqlitePool;
use tauri::AppHandle;

use crate::db;
use crate::tags::tag_key;

#[tauri::command]
pub async fn create_note_from_draft(app: AppHandle, body: String) -> Result<String, String> {
    let pool = db::get_pool(&app)?;
    create_note(&pool, &body).await.map_err(|e| {
        log::error!("Failed to create note from draft: {e}");
        e
    })
}

async fn create_note(pool: &SqlitePool, body: &str) -> Result<String, String> {
    let content: Value =
        serde_json::from_str(body).map_err(|e| format!("Invalid draft body: {e}"))?;
    let mut ids = Vec::new();
    collect_attachment_ids(&content, &mut ids, &mut HashSet::new());
    let mut tags = Vec::new();
    collect_tag_chip_names(&content, &mut tags, &mut HashSet::new());

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let memory_id: String =
        sqlx::query_scalar("INSERT INTO memories (type, body) VALUES ('note', $1) RETURNING id")
            .bind(body)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("Failed to create note: {e}"))?;

    for (position, attachment_id) in ids.iter().enumerate() {
        sqlx::query(
            "INSERT INTO memory_attachments (memory_id, attachment_id, position) VALUES ($1, $2, $3)",
        )
        .bind(&memory_id)
        .bind(attachment_id)
        .bind(position as i64)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to link draft attachment {attachment_id}: {e}"))?;
    }

    for tag in &tags {
        sqlx::query(
            "INSERT OR IGNORE INTO memory_tags (memory_id, tag_name, tag_key, added_by) VALUES ($1, $2, $3, 'user')",
        )
        .bind(&memory_id)
        .bind(tag)
        .bind(tag_key(tag))
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to attach draft tag {tag}: {e}"))?;
    }

    tx.commit().await.map_err(|e| e.to_string())?;
    log::debug!(
        "Created note [{memory_id}] from draft with {} attachments and {} tags",
        ids.len(),
        tags.len()
    );
    Ok(memory_id)
}

fn collect_attachment_ids(node: &Value, ids: &mut Vec<String>, seen: &mut HashSet<String>) {
    let attrs = &node["attrs"];
    let attachment_id = match node["type"].as_str() {
        Some("fileAttachment") => attrs["attachmentId"].as_str(),
        Some("image") => attrs["src"]
            .as_str()
            .and_then(crate::attachment_url::attachment_id_from_url),
        _ => None,
    };
    if let Some(id) = attachment_id.filter(|id| !id.is_empty()) {
        if seen.insert(id.to_string()) {
            ids.push(id.to_string());
        }
    }
    if let Some(children) = node["content"].as_array() {
        for child in children {
            collect_attachment_ids(child, ids, seen);
        }
    }
}

fn collect_tag_chip_names(node: &Value, names: &mut Vec<String>, seen: &mut HashSet<String>) {
    if node["type"].as_str() == Some("tagChip") {
        if let Some(name) = node["attrs"]["name"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            if seen.insert(tag_key(name)) {
                names.push(name.to_string());
            }
        }
    }
    if let Some(children) = node["content"].as_array() {
        for child in children {
            collect_tag_chip_names(child, names, seen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        crate::testing::apply_migrations(&pool).await;
        for (id, mime) in [
            ("aa", "application/pdf"),
            ("bb", "image/heic"),
            ("cc", "image/jpeg"),
        ] {
            sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ($1, $1, $2, 1, $1)")
                .bind(id).bind(mime).execute(&pool).await.unwrap();
        }
        pool
    }

    #[tokio::test]
    async fn draft_chips_and_nested_images_link_once_in_document_order() {
        let pool = pool().await;
        let body = json!({"type": "doc", "content": [
            {"type": "paragraph", "content": [{"type": "text", "text": "Start writing"}]},
            {"type": "fileAttachment", "attrs": {"attachmentId": "aa", "mimeType": "application/pdf"}},
            {"type": "fileAttachment", "attrs": {"attachmentId": "bb", "mimeType": "image/heic"}},
            {"type": "blockquote", "content": [
                {"type": "image", "attrs": {"src": "attachment://cc"}},
                {"type": "image", "attrs": {"src": "http://attachment.localhost/cc"}},
                {"type": "image", "attrs": {"src": "attachment://localhost/cc"}},
                {"type": "image", "attrs": {"src": "attachment://localhost/cc?thumb=7"}},
                {"type": "fileAttachment", "attrs": {"attachmentId": "aa"}},
                {"type": "image", "attrs": {"src": "https://example.com/image.png"}}
            ]}
        ]}).to_string();
        let id = create_note(&pool, &body).await.unwrap();
        let saved: (String, String) =
            sqlx::query_as("SELECT type, body FROM memories WHERE id = $1")
                .bind(&id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(saved, ("note".into(), body));
        let links: Vec<(String, i64)> = sqlx::query_as("SELECT attachment_id, position FROM memory_attachments WHERE memory_id = $1 ORDER BY position")
            .bind(&id).fetch_all(&pool).await.unwrap();
        assert_eq!(
            links,
            vec![("aa".into(), 0), ("bb".into(), 1), ("cc".into(), 2)]
        );
    }

    #[tokio::test]
    async fn text_only_drafts_need_no_attachment_links() {
        let pool = pool().await;
        let body = json!({"type": "doc", "content": [
            {"type": "paragraph", "content": [{"type": "text", "text": "A note"}]}
        ]})
        .to_string();
        let id = create_note(&pool, &body).await.unwrap();
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM memory_attachments WHERE memory_id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn missing_attachment_rolls_back_note_and_links_and_preserves_draft() {
        let pool = pool().await;
        for missing_node in [
            json!({"type": "fileAttachment", "attrs": {"attachmentId": "missing"}}),
            json!({"type": "image", "attrs": {"src": "http://attachment.localhost/deadbeef"}}),
        ] {
            let body = json!({"type": "doc", "content": [
                {"type": "fileAttachment", "attrs": {"attachmentId": "aa"}},
                missing_node
            ]})
            .to_string();
            sqlx::query("INSERT OR REPLACE INTO temporal_drafts (id, body, updated_at) VALUES ('singleton', $1, 1)")
                .bind(&body).execute(&pool).await.unwrap();
            assert!(create_note(&pool, &body).await.is_err());
            let counts: (i64, i64) = sqlx::query_as(
                "SELECT (SELECT COUNT(*) FROM memories), (SELECT COUNT(*) FROM memory_attachments)",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(counts, (0, 0));
            let draft: String =
                sqlx::query_scalar("SELECT body FROM temporal_drafts WHERE id = 'singleton'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(draft, body);
        }
    }

    #[tokio::test]
    async fn invalid_json_cannot_create_a_note() {
        let pool = pool().await;
        assert!(create_note(&pool, "not json").await.is_err());
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn tag_chips_attach_their_tags_once_when_the_note_is_created() {
        let pool = pool().await;
        let chip = |name: &str| json!({"type": "tagChip", "attrs": {"name": name}});
        let body = json!({"type": "doc", "content": [
            {"type": "paragraph", "content": [
                {"type": "text", "text": "Plan "},
                chip("work"),
                chip("work"),
                chip("Deep Focus"),
                chip("  "),
                {"type": "dateChip", "attrs": {"date": "2026-10-15", "label": "Oct 15, 2026"}}
            ]},
            {"type": "blockquote", "content": [
                {"type": "paragraph", "content": [chip("later")]}
            ]}
        ]})
        .to_string();
        let id = create_note(&pool, &body).await.unwrap();
        let tags: Vec<(String, String)> = sqlx::query_as(
            "SELECT tag_name, added_by FROM memory_tags WHERE memory_id = $1 ORDER BY tag_name",
        )
        .bind(&id)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            tags,
            vec![
                ("Deep Focus".into(), "user".into()),
                ("later".into(), "user".into()),
                ("work".into(), "user".into()),
            ]
        );
    }

    #[tokio::test]
    async fn case_variants_of_a_tag_chip_attach_one_tag_under_the_first_spelling() {
        let pool = pool().await;
        let chip = |name: &str| json!({"type": "tagChip", "attrs": {"name": name}});
        let body = json!({"type": "doc", "content": [
            {"type": "paragraph", "content": [
                chip("future"), chip("Future"), chip("FUTURE"), chip("Música"), chip("MÚSICA")
            ]}
        ]})
        .to_string();
        let id = create_note(&pool, &body).await.unwrap();
        let tags: Vec<(String, String)> = sqlx::query_as(
            "SELECT tag_name, tag_key FROM memory_tags WHERE memory_id = $1 ORDER BY tag_key",
        )
        .bind(&id)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            tags,
            vec![
                ("future".into(), "future".into()),
                ("Música".into(), "música".into()),
            ]
        );
    }

    #[tokio::test]
    async fn a_draft_tag_in_another_case_takes_the_spelling_already_in_use() {
        let pool = pool().await;
        let note = |name: &str| {
            json!({"type": "doc", "content": [
                {"type": "paragraph", "content": [{"type": "tagChip", "attrs": {"name": name}}]}
            ]})
            .to_string()
        };
        let first = create_note(&pool, &note("future")).await.unwrap();
        let second = create_note(&pool, &note("FUTURE")).await.unwrap();
        let spellings: Vec<(String, String)> =
            sqlx::query_as("SELECT memory_id, tag_name FROM memory_tags WHERE tag_key = 'future'")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(spellings.len(), 2);
        assert!(spellings.contains(&(first, "future".into())));
        assert!(spellings.contains(&(second, "future".into())));
    }

    #[tokio::test]
    async fn drafts_without_tag_chips_get_no_tags() {
        let pool = pool().await;
        let body = json!({"type": "doc", "content": [
            {"type": "paragraph", "content": [{"type": "text", "text": "#1 priority a@b.com"}]}
        ]})
        .to_string();
        let id = create_note(&pool, &body).await.unwrap();
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM memory_tags WHERE memory_id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 0);
    }
}
