use sqlx::SqliteConnection;

use super::automatic::{self, AutomaticWinner};
use super::conflicts;
use super::error::VersionError;
use super::local::{commit_resource, Committed};
use super::model::{VersionBundle, VersionHeader};
use super::payload::validate_bundle;
use super::peers::record_peer_holds;
use super::spelling::{winning_spelling, Spelling};
use super::store;
use super::vector::{Causality, DeviceId};
use crate::sync::capture::ResourceRef;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Received {
    AlreadyKnown,
    RemoteIsBehind,
    Inserted,
    FastForwarded,
    Converged {
        merge_version_id: String,
    },
    Respelled {
        merge_version_id: String,
    },
    AnalysisMerged {
        merge_version_id: String,
        apply: bool,
    },
    Conflict {
        conflict_id: String,
    },
}

impl Received {
    pub fn needs_apply(&self) -> bool {
        matches!(
            self,
            Self::Inserted
                | Self::FastForwarded
                | Self::Respelled { .. }
                | Self::AnalysisMerged { apply: true, .. }
        )
    }
}

pub async fn accept_remote(
    conn: &mut SqliteConnection,
    device: &DeviceId,
    peer: &DeviceId,
    incoming: &VersionBundle,
) -> Result<Received, VersionError> {
    validate_bundle(incoming)?;
    let remote = &incoming.header;

    let known = store::load_header(conn, &remote.version_id).await?;
    if let Some(known) = &known {
        if !known.same_version_as(remote) {
            return Err(VersionError::VersionIdReused {
                version_id: remote.version_id.clone(),
            });
        }
    }
    require_vector_to_cover_known_parents(conn, remote).await?;
    let head = current_head(conn, device, &remote.resource).await?;
    if known.is_none() {
        store::insert_header(conn, remote).await?;
    }
    if let Some(payload) = &incoming.payload {
        store::insert_payload(conn, &remote.version_id, payload).await?;
    }
    record_peer_holds(conn, peer, remote).await?;
    let needs_comparison = head.as_ref().is_none_or(|head| {
        matches!(
            remote.vector.compare(&head.vector),
            Causality::Equal | Causality::Dominates
        ) && !head.satisfies_advertised(remote)
    });
    if known.is_some() && !needs_comparison {
        return Ok(Received::AlreadyKnown);
    }

    let Some(head) = head else {
        adopt_remote(conn, incoming).await?;
        return Ok(Received::Inserted);
    };
    match remote.vector.compare(&head.vector) {
        Causality::Dominates => {
            adopt_remote(conn, incoming).await?;
            Ok(Received::FastForwarded)
        }
        Causality::Dominated => Ok(Received::RemoteIsBehind),
        Causality::Equal | Causality::Concurrent => {
            settle_concurrent(conn, peer, &head, incoming).await
        }
    }
}

async fn current_head(
    conn: &mut SqliteConnection,
    device: &DeviceId,
    resource: &ResourceRef,
) -> Result<Option<VersionHeader>, VersionError> {
    commit_resource(conn, device, resource).await?;
    store::local_head(conn, resource).await
}

async fn adopt_remote(
    conn: &mut SqliteConnection,
    incoming: &VersionBundle,
) -> Result<(), VersionError> {
    let header = &incoming.header;
    if let Some(payload) = &incoming.payload {
        store::insert_payload(conn, &header.version_id, payload).await?;
    }
    store::set_local_head(conn, &header.resource, &header.version_id).await?;
    conflicts::follow_local_head(conn, header).await
}

async fn settle_concurrent(
    conn: &mut SqliteConnection,
    peer: &DeviceId,
    head: &VersionHeader,
    incoming: &VersionBundle,
) -> Result<Received, VersionError> {
    let remote = &incoming.header;
    if head.content_hash == remote.content_hash {
        return converge(conn, head, remote).await;
    }
    match winning_spelling(conn, head, incoming).await? {
        Some(Spelling::Local) => return converge(conn, head, remote).await,
        Some(Spelling::Remote) => return respell(conn, head, incoming).await,
        None => {}
    }
    if let Some(winner) = automatic::winner(conn, head, incoming).await? {
        let apply = winner == AutomaticWinner::Remote;
        let merge = if apply {
            conflicts::merge_adopting(conn, head, incoming).await?
        } else {
            conflicts::merge_equal(conn, head, remote).await?
        };
        return Ok(Received::AnalysisMerged {
            merge_version_id: merge.version_id,
            apply,
        });
    }
    if let Some(payload) = &incoming.payload {
        store::insert_payload(conn, &remote.version_id, payload).await?;
    }
    let conflict_id = conflicts::record_remote_branch(conn, peer, head, remote).await?;
    Ok(Received::Conflict { conflict_id })
}

async fn converge(
    conn: &mut SqliteConnection,
    head: &VersionHeader,
    remote: &VersionHeader,
) -> Result<Received, VersionError> {
    let merge = conflicts::merge_equal(conn, head, remote).await?;
    Ok(Received::Converged {
        merge_version_id: merge.version_id,
    })
}

async fn respell(
    conn: &mut SqliteConnection,
    head: &VersionHeader,
    incoming: &VersionBundle,
) -> Result<Received, VersionError> {
    let merge = conflicts::merge_adopting(conn, head, incoming).await?;
    Ok(Received::Respelled {
        merge_version_id: merge.version_id,
    })
}

async fn require_vector_to_cover_known_parents(
    conn: &mut SqliteConnection,
    remote: &VersionHeader,
) -> Result<(), VersionError> {
    for parent_id in &remote.parents {
        let Some(parent) = store::load_header(conn, parent_id).await? else {
            continue;
        };
        if parent.resource != remote.resource || !remote.vector.compare(&parent.vector).is_after() {
            return Err(VersionError::invalid(
                "a version must come after every parent it names",
            ));
        }
    }
    Ok(())
}
