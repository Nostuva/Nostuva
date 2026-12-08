use sqlx::SqliteConnection;

use crate::commands::spaces::protect::StagedObject;
use crate::vault::{inspect_object_header, put_blob, put_object_manifest};
use crate::vault_files;
use crate::vault_session::{SessionError, SessionResult};

pub struct Prepared {
    pub blobs: Vec<Vec<u8>>,
    pub objects: Vec<StagedObject>,
    pub private_spaces: std::collections::BTreeSet<String>,
}

impl Prepared {
    pub fn empty() -> Self {
        Self {
            blobs: Vec::new(),
            objects: Vec::new(),
            private_spaces: Default::default(),
        }
    }

    pub fn blob_ids(&self) -> SessionResult<Vec<String>> {
        self.blobs
            .iter()
            .map(|bytes| Ok(crate::vault::inspect_blob(bytes)?.blob_id.to_hex()))
            .collect()
    }

    pub fn absorb(&mut self, other: Prepared) {
        self.blobs.extend(other.blobs);
        self.objects.extend(other.objects);
        self.private_spaces.extend(other.private_spaces);
    }
}

pub async fn begin_immediate(conn: &mut SqliteConnection) -> SessionResult<()> {
    sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await?;
    Ok(())
}

pub async fn settle<T>(conn: &mut SqliteConnection, outcome: SessionResult<T>) -> SessionResult<T> {
    match outcome {
        Ok(value) => {
            sqlx::query("COMMIT").execute(&mut *conn).await?;
            Ok(value)
        }
        Err(error) => {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
            Err(error)
        }
    }
}

pub async fn store(conn: &mut SqliteConnection, prepared: &Prepared) -> SessionResult<()> {
    if !prepared.private_spaces.is_empty() {
        sqlx::query(
            "INSERT OR IGNORE INTO vault_format_requirements VALUES ('private_membership')",
        )
        .execute(&mut *conn)
        .await?;
    }
    for object in &prepared.objects {
        put_object_manifest(conn, &object.header, &object.digest).await?;
    }
    for blob in &prepared.blobs {
        put_blob(conn, blob).await?;
    }
    if !prepared.blobs.is_empty() {
        crate::sync::versions::floor::persist_issued(conn).await?;
    }
    Ok(())
}

pub fn publish_staged(
    attachments: &std::path::Path,
    objects: &[StagedObject],
) -> SessionResult<()> {
    for object in objects {
        let object_id = inspect_object_header(&object.header)?.object_id.to_hex();
        vault_files::publish_staged(attachments, &object_id).map_err(SessionError::Files)?;
    }
    Ok(())
}

pub fn discard_staged(attachments: &std::path::Path, objects: &[StagedObject]) {
    for object in objects {
        let Ok(header) = inspect_object_header(&object.header) else {
            continue;
        };
        if let Ok(path) = vault_files::staged_path(attachments, &header.object_id.to_hex()) {
            let _ = std::fs::remove_file(path);
        }
    }
}
