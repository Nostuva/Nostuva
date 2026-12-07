use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sqlx::SqliteConnection;

use super::{store, VersionError, VersionHeader};

#[derive(Default)]
pub(crate) struct ProofOverlay {
    pub headers: BTreeMap<String, VersionHeader>,
    pub payloads: BTreeMap<String, Arc<[u8]>>,
}

#[derive(Default)]
pub(crate) struct ProofReads {
    pub headers: BTreeSet<String>,
    pub payloads: BTreeSet<String>,
}

pub(crate) struct History<'a> {
    pub conn: &'a mut SqliteConnection,
    pub overlay: &'a ProofOverlay,
    pub used: ProofReads,
}

impl<'a> History<'a> {
    pub fn new(conn: &'a mut SqliteConnection, overlay: &'a ProofOverlay) -> Self {
        Self {
            conn,
            overlay,
            used: ProofReads::default(),
        }
    }

    pub async fn header(&mut self, id: &str) -> Result<Option<VersionHeader>, VersionError> {
        if let Some(header) = self.overlay.headers.get(id) {
            self.used.headers.insert(id.to_string());
            return Ok(Some(header.clone()));
        }
        store::load_header(self.conn, id).await
    }

    pub fn is_proof_payload(&self, header: &VersionHeader) -> bool {
        self.overlay.payloads.keys().any(|id| {
            id == &header.version_id
                || self.overlay.headers.get(id).is_some_and(|other| {
                    other.resource == header.resource && other.content_hash == header.content_hash
                })
        })
    }

    pub async fn payload(
        &mut self,
        header: &VersionHeader,
    ) -> Result<Option<Arc<[u8]>>, VersionError> {
        let found = self.overlay.payloads.iter().find(|(id, _)| {
            id.as_str() == header.version_id
                || self.overlay.headers.get(*id).is_some_and(|other| {
                    other.resource == header.resource && other.content_hash == header.content_hash
                })
        });
        if let Some((id, bytes)) = found {
            self.used.payloads.insert(id.clone());
            self.used.headers.insert(id.clone());
            return Ok(Some(Arc::clone(bytes)));
        }
        Ok(store::load_verified_payload(self.conn, header)
            .await?
            .map(Arc::from))
    }
}

pub(crate) async fn persist_proof(
    conn: &mut SqliteConnection,
    overlay: &ProofOverlay,
    used: &ProofReads,
) -> Result<(), VersionError> {
    for id in used.headers.iter().chain(&used.payloads) {
        let Some(header) = overlay.headers.get(id) else {
            continue;
        };
        if let Some(known) = store::load_header(conn, id).await? {
            if !known.same_version_as(header) {
                return Err(VersionError::VersionIdReused {
                    version_id: id.clone(),
                });
            }
        } else {
            store::insert_header(conn, header).await?;
        }
    }
    for id in &used.payloads {
        if let Some(bytes) = overlay.payloads.get(id) {
            store::insert_payload(conn, id, bytes).await?;
        }
    }
    Ok(())
}
