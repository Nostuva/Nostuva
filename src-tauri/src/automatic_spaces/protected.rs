use std::collections::BTreeSet;

use serde::Serialize;

use super::query::SavedQuery;
use crate::aggregate::MemoryAggregateV1;
use crate::search::blocks::{block_text, BlockKind};
use crate::search::memory_search::SemanticQuery;
use crate::vault_session::{latest_profile, SessionEpoch, SessionError, SessionResult, Sessions};
use crate::vault_write::WriteContext;

#[derive(Debug, Serialize)]
pub struct Mismatch {
    pub memory_id: String,
    pub title: String,
}

#[derive(Debug, Serialize)]
pub struct Review {
    pub automatic: bool,
    pub joined: Vec<String>,
    pub mismatches: Vec<Mismatch>,
}

pub(crate) fn ordinary_review() -> Review {
    Review {
        automatic: false,
        joined: Vec::new(),
        mismatches: Vec::new(),
    }
}

pub fn fingerprint(aggregate: &MemoryAggregateV1) -> SessionResult<String> {
    Ok(crate::vault_session::matchable_fingerprint(aggregate))
}

pub async fn review(
    pool: &sqlx::SqlitePool,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
) -> SessionResult<Review> {
    let session = sessions.get(space_id, epoch)?;
    if !session.projection.space.automatic {
        return Ok(ordinary_review());
    }
    let profile = {
        let mut conn = pool.acquire().await?;
        latest_profile(&mut conn, &session.key()).await?
    };
    review_projection(&session, &profile)
}

pub(crate) fn review_projection(
    session: &crate::vault_session::Session,
    profile: &crate::vault::SealedProfile,
) -> SessionResult<Review> {
    session.ensure_open()?;
    let saved = match SavedQuery::read(&profile.space.query_string) {
        Ok(saved) => saved,
        Err(_) if !profile.automatic => {
            return Ok(Review {
                automatic: false,
                joined: Vec::new(),
                mismatches: Vec::new(),
            })
        }
        Err(_) => {
            return Err(SessionError::Invalid(
                "Couldn't read the protected search".into(),
            ))
        }
    };
    let empty = crate::vault::private_membership::PrivateMembership::default();
    let state = profile.private_membership.as_ref().unwrap_or(&empty);
    let exact = text_matches(session, &saved.query);
    let mut mismatches = Vec::new();
    for memory in session.projection.list() {
        let id = &memory.aggregate.memory.id;
        if state.manual.contains(id)
            || (super::protected_filters::matches(&saved.query, &memory.aggregate)
                && (exact.contains(id) || state.meaning.contains(id)))
        {
            continue;
        }
        let hash = fingerprint(&memory.aggregate)?;
        if state
            .kept
            .get(id)
            .is_some_and(|hashes| hashes.contains(&hash))
        {
            continue;
        }
        let record = &memory.aggregate.memory;
        let title = record
            .title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                let body = crate::vault_session::plain_text_of_body(
                    record.body.as_deref().unwrap_or_default(),
                );
                if body.trim().is_empty() {
                    "Untitled memory".into()
                } else {
                    body.chars().take(80).collect()
                }
            });
        mismatches.push(Mismatch {
            memory_id: id.clone(),
            title,
        });
    }
    Ok(Review {
        automatic: true,
        joined: Vec::new(),
        mismatches,
    })
}

fn text_matches(
    session: &crate::vault_session::Session,
    query: &super::query::SpaceQuery,
) -> BTreeSet<String> {
    let supported: Vec<_> = query
        .blocks
        .iter()
        .filter(|block| block.kind == BlockKind::Text)
        .collect();
    let text = supported
        .iter()
        .filter_map(|block| block_text(block).ok())
        .collect::<Vec<_>>()
        .join(", ");
    if supported.is_empty() {
        session
            .projection
            .list()
            .map(|memory| memory.aggregate.memory.id.clone())
            .collect()
    } else {
        session
            .projection
            .search_text(&text)
            .hits
            .into_iter()
            .map(|(memory, _)| memory.aggregate.memory.id.clone())
            .collect()
    }
}

#[derive(Serialize)]
pub struct QueryPreview {
    pub query: super::query::SpaceQuery,
    pub memory_ids: Vec<String>,
    pub memories: Vec<crate::vault_session::MemoryCardView>,
    pub joining: Vec<String>,
    pub leaving: Vec<String>,
    pub hand_added: Vec<String>,
    pub found_by_meaning: Vec<String>,
}

pub async fn preview_query(
    pool: &sqlx::SqlitePool,
    session: &crate::vault_session::Session,
    query: super::query::SpaceQuery,
) -> SessionResult<QueryPreview> {
    if !session.projection.space.automatic {
        return Err(SessionError::Invalid(
            "This is not an automatic space".into(),
        ));
    }
    let query = query
        .pin(&chrono::Local::now())
        .map_err(|_| SessionError::Invalid("Invalid protected search".into()))?;
    let profile = {
        let mut conn = pool.acquire().await?;
        latest_profile(&mut conn, &session.key()).await?
    };
    let state = profile.private_membership.unwrap_or_default();
    let exact = text_matches(session, &query);
    let mut preview = QueryPreview {
        query,
        memory_ids: Vec::new(),
        memories: Vec::new(),
        joining: Vec::new(),
        leaving: Vec::new(),
        hand_added: Vec::new(),
        found_by_meaning: Vec::new(),
    };
    for memory in session.projection.list() {
        let id = &memory.aggregate.memory.id;
        let manual = state.manual.contains(id);
        let matched = !preview.query.blocks.is_empty()
            && exact.contains(id)
            && super::protected_filters::matches(&preview.query, &memory.aggregate);
        if manual {
            preview.hand_added.push(id.clone());
        }
        if manual || matched {
            preview.memory_ids.push(id.clone());
        } else {
            preview.leaving.push(id.clone());
        }
        preview
            .memories
            .push(crate::vault_session::card_view(memory));
    }
    session.ensure_open()?;
    Ok(preview)
}

pub async fn open_space(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    semantic: Option<SemanticQuery<'_>>,
) -> SessionResult<Review> {
    let session = sessions.get(space_id, epoch)?;
    let epoch = Some(session.epoch);
    if !session.projection.space.automatic {
        return Ok(ordinary_review());
    }
    let mut checked = session.automatic_check().await;
    let revision = library_revision(ctx.pool).await?;
    if *checked == Some(revision) {
        return review(ctx.pool, sessions, space_id, epoch).await;
    }
    let profile = {
        let mut conn = ctx.pool.acquire().await?;
        latest_profile(&mut conn, &session.key()).await?
    };
    open_prepared(
        ctx,
        sessions,
        space_id,
        epoch,
        profile,
        semantic,
        &mut checked,
    )
    .await
}

pub(crate) async fn open_prepared(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    profile: crate::vault::SealedProfile,
    semantic: Option<SemanticQuery<'_>>,
    checked: &mut Option<i64>,
) -> SessionResult<Review> {
    let session = sessions.get(space_id, epoch)?;
    let before = library_revision(ctx.pool).await?;
    let saved = match SavedQuery::read(&profile.space.query_string) {
        Ok(saved) => saved,
        Err(_) => return review_projection(&session, &profile),
    };
    let exact = super::engine::matches(ctx.pool, &saved.query, None, None)
        .await
        .map_err(|error| evaluation_error("exact", error))?;
    let matched = if semantic.is_some() {
        super::engine::matches(ctx.pool, &saved.query, semantic, None)
            .await
            .map_err(|error| evaluation_error("meaning", error))?
    } else {
        exact.clone()
    };
    let meaning = matched.difference(&exact).cloned().collect();
    let ids: Vec<_> = matched.into_iter().collect();
    let (joined, revision) = if ids.is_empty() {
        (Vec::new(), before)
    } else {
        let moved = crate::vault_write::move_in_automatic_at(
            ctx, sessions, space_id, epoch, &ids, &meaning, before,
        )
        .await?;
        (moved.memory_ids, moved.library_revision)
    };
    let mut result = if joined.is_empty() {
        review_projection(&session, &profile)?
    } else {
        review(ctx.pool, sessions, space_id, epoch).await?
    };
    result.joined = joined;
    *checked = Some(revision);
    Ok(result)
}

fn evaluation_error(stage: &str, error: String) -> SessionError {
    use sha2::{Digest, Sha256};
    let kind = if error.contains("database") || error.contains("SQL") {
        "storage"
    } else {
        "predicate"
    };
    let fingerprint = hex::encode(Sha256::digest(error.as_bytes()));
    log::warn!("[protected automatic space] stage={stage} error_kind={kind} error_fingerprint={fingerprint}");
    SessionError::Invalid("Couldn't evaluate the protected search".into())
}

pub(crate) async fn library_revision(pool: &sqlx::SqlitePool) -> SessionResult<i64> {
    Ok(
        sqlx::query_scalar(
            "SELECT revision FROM automatic_space_library_clock WHERE singleton = 1",
        )
        .fetch_one(pool)
        .await?,
    )
}
