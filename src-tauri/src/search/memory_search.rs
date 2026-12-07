use crate::search::blocks::{Block, BlockKind, HasName, TypeName};
use crate::search::dates::{parse_date_value, DateParse};
use crate::search::db::{exact_word_sql, fts_exact_word_expression, fts_match_expression};
use crate::search::TextTerm;
use crate::structs::SearchedMemory;
use crate::tags::tag_key;
use crate::vectors::{Modality, VectorHit, VectorIndex};
use chrono::Local;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;

pub const COLOR_TOLERANCE: i32 = 2;
const DEFAULT_RANKED_LIMIT: usize = 200;
/// Results that come back with their card rows. The grid lays out later
/// results from the library index and asks for their cards as they come on
/// screen, so a filter that matches the whole library answers with ids
/// instead of every memory's content.
pub const RESULT_CARDS: usize = 100;
const RECIPROCAL_RANK_OFFSET: f32 = 60.0;
const VISIBLE_MEMORY: &str = "m.deleted_at IS NULL";

pub fn is_semantic_match(cosine: f32, modality: Modality) -> bool {
    modality.accepts_semantic_score(cosine)
}

pub struct SemanticQuery<'a> {
    pub model_key: &'a str,
    pub embedding: &'a [f32],
}

#[derive(Debug, Clone, Serialize)]
pub struct BlockStatus {
    pub index: usize,
    pub matches: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchOutcome {
    pub semantic_pending: bool,
    /// Every result's id, in order.
    pub ids: Vec<String>,
    /// Card rows of the first `RESULT_CARDS` results, in the same order.
    pub memories: Vec<SearchedMemory>,
    pub blocks: Vec<BlockStatus>,
}

pub fn semantic_words(blocks: &[Block]) -> String {
    blocks
        .iter()
        .filter(|block| is_positive_word_block(block))
        .map(Block::value)
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_positive_word_block(block: &Block) -> bool {
    block.kind == BlockKind::Text && !block.negated && !block.exact
}

fn positive_text_terms(blocks: &[Block]) -> Vec<TextTerm> {
    blocks
        .iter()
        .filter(|block| block.kind == BlockKind::Text && !block.negated)
        .flat_map(|block| text_terms(block))
        .collect()
}

fn text_terms(block: &Block) -> Vec<TextTerm> {
    if block.exact {
        vec![TextTerm::phrase(block.value())]
    } else {
        block.value().split(' ').map(TextTerm::word).collect()
    }
}

#[derive(Clone)]
enum Bind {
    Text(String),
    Int(i64),
}

#[derive(Clone)]
struct Predicate {
    sql: String,
    binds: Vec<Bind>,
}

impl Predicate {
    fn new(sql: &str, binds: Vec<Bind>) -> Self {
        Self {
            sql: sql.to_string(),
            binds,
        }
    }

    fn never() -> Self {
        Self::new("0", Vec::new())
    }

    fn negated(self) -> Self {
        Self {
            sql: format!("NOT ({})", self.sql),
            binds: self.binds,
        }
    }

    fn and(&mut self, other: Predicate) {
        self.sql.push_str(" AND ");
        self.sql.push_str(&other.sql);
        self.binds.extend(other.binds);
    }
}

struct CandidateFilter {
    scope: Predicate,
    clause: Predicate,
}

impl CandidateFilter {
    fn for_blocks(blocks: &[Block], space_id: Option<&str>) -> Result<Self, String> {
        Self::for_membership(blocks, space_id, &[], None)
    }

    fn for_membership(
        blocks: &[Block],
        space_id: Option<&str>,
        dates: &[PinnedDate],
        memory_id: Option<&str>,
    ) -> Result<Self, String> {
        let mut scope = scope_predicate(space_id);
        if let Some(id) = memory_id {
            scope.and(Predicate::new("m.id = ?", vec![Bind::Text(id.into())]));
        }
        let mut clause = scope.clone();
        let now = Local::now();
        for (index, block) in blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| !is_positive_word_block(b))
        {
            let predicate = if let Some(date) = dates.iter().find(|d| d.block_index == index) {
                let range = Predicate::new(
                    "(m.date_at >= ? AND m.date_at < ?)",
                    vec![Bind::Int(date.from_ms), Bind::Int(date.to_ms)],
                );
                if block.negated {
                    range.negated()
                } else {
                    range
                }
            } else {
                block_predicate(block, &now)?
            };
            clause.and(predicate);
        }
        Ok(Self { scope, clause })
    }
}

fn scope_predicate(space_id: Option<&str>) -> Predicate {
    let mut scope = Predicate::new(
        &format!(
            "{VISIBLE_MEMORY} AND NOT {}",
            crate::vault_locks::memory_shows_held_sql("m.id")
        ),
        Vec::new(),
    );
    if let Some(space_id) = space_id {
        scope.and(Predicate::new(
            "m.id IN (SELECT sm.memory_id FROM effective_space_memories sm WHERE sm.space_id = ?)",
            vec![Bind::Text(space_id.to_string())],
        ));
    }
    scope
}

fn block_predicate<Tz: chrono::TimeZone>(
    block: &Block,
    now: &chrono::DateTime<Tz>,
) -> Result<Predicate, String> {
    let predicate = unnegated_predicate(block, now)?;
    Ok(if block.negated {
        predicate.negated()
    } else {
        predicate
    })
}

fn unnegated_predicate<Tz: chrono::TimeZone>(
    block: &Block,
    now: &chrono::DateTime<Tz>,
) -> Result<Predicate, String> {
    Ok(match block.kind {
        BlockKind::Tag => tag_predicate(block.value()),
        BlockKind::Date => date_predicate(block.value(), now)?,
        BlockKind::Type => type_predicate(block.value())?,
        BlockKind::Has => has_predicate(block.value())?,
        BlockKind::Text => text_predicate(block),
    })
}

fn tag_predicate(name: &str) -> Predicate {
    Predicate::new(
        "EXISTS (SELECT 1 FROM memory_tags mt WHERE mt.memory_id = m.id AND mt.tag_key = ?)",
        vec![Bind::Text(tag_key(name))],
    )
}

fn date_predicate<Tz: chrono::TimeZone>(
    value: &str,
    now: &chrono::DateTime<Tz>,
) -> Result<Predicate, String> {
    match parse_date_value(value, now) {
        DateParse::Complete { reading, .. } => Ok(Predicate::new(
            "(m.date_at >= ? AND m.date_at < ?)",
            vec![Bind::Int(reading.from_ms), Bind::Int(reading.to_ms)],
        )),
        _ => Err(format!("Not a complete date: {value}")),
    }
}

fn type_predicate(value: &str) -> Result<Predicate, String> {
    let name = TypeName::parse(value).ok_or_else(|| format!("Unknown type: {value}"))?;
    let mut alternatives = Vec::new();
    let mut binds = Vec::new();
    let types = name.memory_types();
    if !types.is_empty() {
        alternatives.push(format!("m.type IN ({})", placeholders(types.len())));
        binds.extend(types.iter().map(|kind| Bind::Text(kind.to_string())));
    }
    if let Some(mime) = name.attachment_mime() {
        alternatives.push(
            "EXISTS (SELECT 1 FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id WHERE ma.memory_id = m.id AND a.mime_type = ?)"
                .to_string(),
        );
        binds.push(Bind::Text(mime.to_string()));
    }
    Ok(Predicate {
        sql: format!("({})", alternatives.join(" OR ")),
        binds,
    })
}

fn has_predicate(value: &str) -> Result<Predicate, String> {
    let name = HasName::parse(value).ok_or_else(|| format!("Unknown has filter: {value}"))?;
    let sql = match name {
        HasName::Tasks => {
            "EXISTS (SELECT 1 FROM memory_task_items ti WHERE ti.memory_id = m.id AND ti.deleted_at IS NULL)"
        }
        HasName::OpenTasks => {
            "EXISTS (SELECT 1 FROM memory_task_items ti WHERE ti.memory_id = m.id AND ti.deleted_at IS NULL AND ti.state = 'pending')"
        }
        HasName::Repeat => {
            "EXISTS (SELECT 1 FROM memory_schedules ms WHERE ms.memory_id = m.id AND ms.enabled = 1 AND ms.mode = 'recurring')"
        }
    };
    Ok(Predicate::new(sql, Vec::new()))
}

fn text_predicate(block: &Block) -> Predicate {
    let Some(expression) = fts_match_expression(&text_terms(block)) else {
        return Predicate::never();
    };
    Predicate::new(
        "m.id IN (SELECT memory_id FROM memories_fts WHERE memories_fts MATCH ?)",
        vec![Bind::Text(expression)],
    )
}

fn bind_all<'q>(
    mut query: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>>,
    binds: &'q [Bind],
) -> sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>> {
    for bind in binds {
        query = match bind {
            Bind::Text(value) => query.bind(value.as_str()),
            Bind::Int(value) => query.bind(*value),
        };
    }
    query
}

fn placeholders(count: usize) -> String {
    vec!["?"; count].join(", ")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedDate {
    pub block_index: usize,
    pub from_ms: i64,
    pub to_ms: i64,
}

pub(crate) fn validate_membership_query(
    blocks: &[Block],
    dates: &[PinnedDate],
) -> Result<(), String> {
    CandidateFilter::for_membership(blocks, None, dates, None).map(|_| ())
}

pub async fn matching_memory_ids(
    pool: &SqlitePool,
    blocks: &[Block],
    dates: &[PinnedDate],
    color: Option<&str>,
    semantic: Option<SemanticQuery<'_>>,
    memory_id: Option<&str>,
) -> Result<std::collections::BTreeSet<String>, String> {
    let mut filter = CandidateFilter::for_membership(blocks, None, dates, memory_id)?;
    if let Some(color) = color {
        use crate::media::color::{hex_to_rgb, named_color_to_rgb, quantize_lab, rgb_to_lab};
        let rgb = hex_to_rgb(color)
            .or_else(|| named_color_to_rgb(color))
            .ok_or_else(|| format!("Invalid color: {color}"))?;
        let (l, a, b) = quantize_lab(&rgb_to_lab(rgb));
        let mut binds = Vec::new();
        for bin in [l, a, b] {
            binds.extend([
                Bind::Int((bin - COLOR_TOLERANCE) as i64),
                Bind::Int((bin + COLOR_TOLERANCE) as i64),
            ]);
        }
        filter.clause.and(Predicate::new(
            "EXISTS (SELECT 1 FROM memory_colors c WHERE c.memory_id = m.id AND c.lab_l BETWEEN ? AND ? AND c.lab_a BETWEEN ? AND ? AND c.lab_b BETWEEN ? AND ?)", binds));
    }
    let terms = positive_text_terms(blocks);
    let mut ids: std::collections::BTreeSet<String> = if terms.is_empty() {
        filter_only_ids(pool, &filter, None).await?
    } else {
        lexical_ids(pool, &filter, &terms, i64::MAX as usize).await?
    }
    .into_iter()
    .collect();
    if let Some(semantic) = semantic.filter(|_| !semantic_words(blocks).is_empty()) {
        let sql = format!(
            "SELECT s.memory_id, s.model_id, s.dimension, s.data_json
            FROM memory_signals s JOIN memories m ON m.id = s.memory_id
            WHERE s.signal_type = 'embedding' AND s.model_id = ?
            AND NOT (s.producer = ? AND COALESCE(s.version, '') != ?) AND {} ORDER BY s.created_at ASC",
            filter.clause.sql
        );
        let query = sqlx::query(&sql)
            .bind(semantic.model_key)
            .bind(crate::media::embeddings::EMBEDDING_MODEL_KEY)
            .bind(crate::media::embeddings::MODEL_VERSION);
        let rows = bind_all(query, &filter.clause.binds)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Automatic space embedding candidates: {e}"))?;
        let mut latest = HashMap::new();
        for row in rows {
            let vector = crate::vectors::StoredVector::read(
                &row.get::<String, _>("model_id"),
                row.get("dimension"),
                &row.get::<String, _>("data_json"),
            );
            let Ok(vector) = vector else { continue };
            latest.insert(
                (row.get::<String, _>("memory_id"), vector.modality),
                crate::vectors::relevant_similarity(
                    semantic.model_key,
                    semantic.embedding,
                    &vector.embedding,
                ),
            );
        }
        let mut best: HashMap<String, (f32, crate::vectors::Modality)> = HashMap::new();
        for modality in [
            crate::vectors::Modality::Image,
            crate::vectors::Modality::Text,
        ] {
            for ((id, kind), similarity) in &latest {
                if *kind != modality {
                    continue;
                }
                let Some(similarity) = similarity else {
                    continue;
                };
                if best
                    .get(id)
                    .is_none_or(|(previous, _)| similarity > previous)
                {
                    best.insert(id.clone(), (*similarity, modality));
                }
            }
        }
        ids.extend(best.into_iter().filter_map(|(id, (similarity, modality))| {
            is_semantic_match(similarity, modality).then_some(id)
        }));
    }
    Ok(ids)
}

pub async fn active_memory_ids(
    pool: &SqlitePool,
    ids: &[String],
) -> Result<std::collections::HashSet<String>, String> {
    let mut active = std::collections::HashSet::new();
    for chunk in ids.chunks(500) {
        let sql = format!(
            "SELECT m.id AS id FROM memories m WHERE m.id IN ({}) AND m.deleted_at IS NULL",
            placeholders(chunk.len())
        );
        let mut query = sqlx::query(&sql);
        for id in chunk {
            query = query.bind(id.as_str());
        }
        let rows = query
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Failed to check memory visibility: {}", e))?;
        active.extend(rows.iter().map(|row| row.get::<String, _>("id")));
    }
    Ok(active)
}

pub async fn search_memories(
    pool: &SqlitePool,
    index: &VectorIndex,
    blocks: &[Block],
    semantic: Option<SemanticQuery<'_>>,
    limit: Option<usize>,
    space_id: Option<&str>,
) -> Result<SearchOutcome, String> {
    let model_key = semantic
        .as_ref()
        .map_or(crate::media::embeddings::EMBEDDING_MODEL_KEY, |s| {
            s.model_key
        });
    let embedding = semantic.map(|s| s.embedding.to_vec());
    search_memories_while_embedding(
        pool,
        index,
        blocks,
        model_key,
        std::future::ready(embedding),
        limit,
        space_id,
    )
    .await
}

/// `search_memories` with the query embedding still being computed: the word
/// search runs while the model works, and the embedding is awaited only where
/// the semantic hits join.
pub async fn search_memories_while_embedding(
    pool: &SqlitePool,
    index: &VectorIndex,
    blocks: &[Block],
    model_key: &str,
    embedding: impl std::future::Future<Output = Option<Vec<f32>>>,
    limit: Option<usize>,
    space_id: Option<&str>,
) -> Result<SearchOutcome, String> {
    let filter = CandidateFilter::for_blocks(blocks, space_id)?;
    let terms = positive_text_terms(blocks);
    let wants_semantic = !semantic_words(blocks).is_empty();

    let (ranked, semantic_found) = if terms.is_empty() {
        let ids = filter_only_ids_at_once(pool, &filter, limit).await?;
        (
            ids.into_iter().map(|id| (id, 0.0, Vec::new())).collect(),
            false,
        )
    } else {
        let semantic = SemanticSource {
            model_key,
            embedding,
            wanted: wants_semantic,
        };
        ranked_by_text(pool, index, &filter, &terms, semantic, limit, space_id).await?
    };
    let ids: Vec<String> = ranked.iter().map(|(id, _, _)| id.clone()).collect();
    let memories = hydrate(pool, ranked.into_iter().take(RESULT_CARDS).collect()).await?;
    let blocks = block_statuses(pool, &filter, blocks, semantic_found, !ids.is_empty()).await?;

    Ok(SearchOutcome {
        semantic_pending: false,
        ids,
        memories,
        blocks,
    })
}

struct SemanticSource<'a, F> {
    model_key: &'a str,
    embedding: F,
    wanted: bool,
}

async fn ranked_by_text<F: std::future::Future<Output = Option<Vec<f32>>>>(
    pool: &SqlitePool,
    index: &VectorIndex,
    filter: &CandidateFilter,
    terms: &[TextTerm],
    semantic: SemanticSource<'_, F>,
    limit: Option<usize>,
    space_id: Option<&str>,
) -> Result<(Vec<(String, f32, Vec<String>)>, bool), String> {
    let limit = limit.unwrap_or(DEFAULT_RANKED_LIMIT);
    let mut rankings: Vec<(&'static str, Vec<String>)> = Vec::new();
    let mut semantic_found = false;

    let (lexical, embedding) =
        futures_util::join!(lexical_ids(pool, filter, terms, limit), semantic.embedding);
    rankings.push(("text", lexical?));

    let embedding = embedding.filter(|_| semantic.wanted);
    if let Some(embedding) = embedding.as_deref() {
        let semantic = SemanticQuery {
            model_key: semantic.model_key,
            embedding,
        };
        let hits = if space_id.is_some() {
            scoped_semantic_hits(pool, index, filter, &semantic, limit).await?
        } else {
            semantic_hits(pool, index, filter, &semantic, limit).await?
        };
        semantic_found = !hits.is_empty();
        let (image, text): (Vec<VectorHit>, Vec<VectorHit>) = hits
            .into_iter()
            .partition(|hit| hit.modality == crate::vectors::Modality::Image);
        rankings.push((
            "semantic_image",
            image.into_iter().map(|hit| hit.memory_id).collect(),
        ));
        rankings.push((
            "semantic_text",
            text.into_iter().map(|hit| hit.memory_id).collect(),
        ));
    }

    Ok((reciprocal_rank_fusion(rankings, limit), semantic_found))
}

/// Every result satisfies each positive block in the same scope, so only an
/// empty answer or a negated block needs its own check.
async fn block_statuses(
    pool: &SqlitePool,
    filter: &CandidateFilter,
    blocks: &[Block],
    semantic_found: bool,
    found_any: bool,
) -> Result<Vec<BlockStatus>, String> {
    let now = Local::now();
    let mut statuses = Vec::with_capacity(blocks.len());
    for (index, block) in blocks.iter().enumerate() {
        let matches = (found_any && !block.negated)
            || (is_positive_word_block(block) && semantic_found)
            || block_matches_any(pool, filter, block, &now).await?;
        statuses.push(BlockStatus { index, matches });
    }
    Ok(statuses)
}

async fn block_matches_any<Tz: chrono::TimeZone>(
    pool: &SqlitePool,
    filter: &CandidateFilter,
    block: &Block,
    now: &chrono::DateTime<Tz>,
) -> Result<bool, String> {
    let mut predicate = filter.scope.clone();
    predicate.and(unnegated_predicate(block, now)?);
    let sql = format!("SELECT 1 FROM memories m WHERE {} LIMIT 1", predicate.sql);
    let row = bind_all(sqlx::query(&sql), &predicate.binds)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("Block status check failed: {e}"))?;
    Ok(row.is_some())
}

async fn filter_only_ids(
    pool: &SqlitePool,
    filter: &CandidateFilter,
    limit: Option<usize>,
) -> Result<Vec<String>, String> {
    let mut sql = format!(
        "SELECT m.id AS id FROM memories m WHERE {} ORDER BY m.date_at DESC, m.id DESC",
        filter.clause.sql
    );
    if let Some(limit) = limit {
        sql.push_str(&format!(" LIMIT {}", limit));
    }

    let rows = bind_all(sqlx::query(&sql), &filter.clause.binds)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Filter search failed: {}", e))?;
    Ok(rows.iter().map(|row| row.get("id")).collect())
}

/// A filter-only answer in one pass over the visible-date index: the filter
/// already holds the scope, so ids come back in order. They come back as one
/// JSON row: a filter can match the whole library, and decoding 10,000 rows
/// one by one through sqlx took longer than the query.
async fn filter_only_ids_at_once(
    pool: &SqlitePool,
    filter: &CandidateFilter,
    limit: Option<usize>,
) -> Result<Vec<String>, String> {
    let mut ids = format!(
        "SELECT m.id FROM memories m WHERE {} ORDER BY m.date_at DESC, m.id DESC",
        filter.clause.sql
    );
    if let Some(limit) = limit {
        ids.push_str(&format!(" LIMIT {}", limit));
    }
    let sql = format!("SELECT json_group_array(id) AS ids FROM ({ids})");
    let row = bind_all(sqlx::query(&sql), &filter.clause.binds)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Filter search failed: {}", e))?;
    serde_json::from_str(row.get::<&str, _>("ids"))
        .map_err(|e| format!("Filter search failed: {}", e))
}

async fn visible_ids(
    pool: &SqlitePool,
    filter: &CandidateFilter,
) -> Result<std::collections::HashSet<String>, String> {
    let sql = format!(
        "SELECT m.id AS id FROM memories m WHERE {}",
        filter.clause.sql
    );
    let rows = bind_all(sqlx::query(&sql), &filter.clause.binds)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Scoped candidate filter failed: {}", e))?;
    Ok(rows.iter().map(|row| row.get("id")).collect())
}

/// Ranks the FTS matches in a subquery and reaches the memory through
/// `memory_fts_keys`: reading `memory_id` from each FTS row inside the join
/// took twice as long for a short prefix that matches most of the library
/// (`hi`: 47 → 20 ms on 9,816 memories).
async fn lexical_ids(
    pool: &SqlitePool,
    filter: &CandidateFilter,
    terms: &[TextTerm],
    limit: usize,
) -> Result<Vec<String>, String> {
    let Some(match_expression) = fts_match_expression(terms) else {
        return Ok(Vec::new());
    };

    let exact_word_match = fts_exact_word_expression(terms);
    let exactness = exact_word_sql(&exact_word_match);
    let sql = format!(
        r#"SELECT k.memory_id AS id
        FROM (SELECT rowid AS fts_rowid, rank, {} AS exact_word
              FROM memories_fts WHERE memories_fts MATCH ?) fts
        JOIN memory_fts_keys k ON k.fts_rowid = fts.fts_rowid
        JOIN memories m ON m.id = k.memory_id
        WHERE {}
        {}
        LIMIT ?"#,
        exactness.column, filter.clause.sql, exactness.order
    );

    let mut query = sqlx::query(&sql);
    if let Some(exact) = &exact_word_match {
        query = query.bind(exact.as_str());
    }
    let rows = bind_all(query.bind(match_expression.as_str()), &filter.clause.binds)
        .bind(limit as i64)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Text search failed: {}", e))?;
    Ok(rows.iter().map(|row| row.get("id")).collect())
}

/// The word ranking alone, for the library benchmarks.
#[cfg(test)]
pub(crate) async fn lexical_ids_for(
    pool: &SqlitePool,
    blocks: &[Block],
    limit: usize,
) -> Result<Vec<String>, String> {
    let filter = CandidateFilter::for_blocks(blocks, None)?;
    lexical_ids(pool, &filter, &positive_text_terms(blocks), limit).await
}

async fn semantic_hits(
    pool: &SqlitePool,
    index: &VectorIndex,
    filter: &CandidateFilter,
    semantic: &SemanticQuery<'_>,
    limit: usize,
) -> Result<Vec<VectorHit>, String> {
    let hits: Vec<VectorHit> = index
        .search_relevant(semantic.model_key, semantic.embedding, limit)?
        .into_iter()
        .filter(|hit| is_semantic_match(hit.similarity, hit.modality))
        .collect();
    if hits.is_empty() {
        return Ok(hits);
    }

    forget_deleted(pool, index, &hits).await?;

    let sql = format!(
        "SELECT m.id AS id FROM memories m WHERE m.id IN ({}) AND {}",
        placeholders(hits.len()),
        filter.clause.sql
    );
    let mut query = sqlx::query(&sql);
    for hit in &hits {
        query = query.bind(hit.memory_id.as_str());
    }
    let rows = bind_all(query, &filter.clause.binds)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Semantic candidate filter failed: {}", e))?;

    let allowed: std::collections::HashSet<String> = rows.iter().map(|row| row.get("id")).collect();
    Ok(hits
        .into_iter()
        .filter(|hit| allowed.contains(&hit.memory_id))
        .collect())
}

/// A space's semantic hits: only its visible members are scored, so the walk is
/// bounded by the space, not the library.
async fn scoped_semantic_hits(
    pool: &SqlitePool,
    index: &VectorIndex,
    filter: &CandidateFilter,
    semantic: &SemanticQuery<'_>,
    limit: usize,
) -> Result<Vec<VectorHit>, String> {
    let members = visible_ids(pool, filter).await?;
    if members.is_empty() {
        return Ok(Vec::new());
    }
    Ok(index
        .search_relevant_within(semantic.model_key, semantic.embedding, limit, &members)?
        .into_iter()
        .filter(|hit| is_semantic_match(hit.similarity, hit.modality))
        .collect())
}

async fn forget_deleted(
    pool: &SqlitePool,
    index: &VectorIndex,
    hits: &[VectorHit],
) -> Result<(), String> {
    let sql = format!(
        "SELECT id FROM memories WHERE deleted_at IS NOT NULL AND id IN ({})",
        placeholders(hits.len())
    );
    let mut query = sqlx::query(&sql);
    for hit in hits {
        query = query.bind(hit.memory_id.as_str());
    }
    let rows = query
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to check deleted memories: {}", e))?;
    for row in rows {
        let memory_id: String = row.get("id");
        index.remove_memory(&memory_id)?;
    }
    Ok(())
}

fn reciprocal_rank_fusion(
    rankings: Vec<(&'static str, Vec<String>)>,
    limit: usize,
) -> Vec<(String, f32, Vec<String>)> {
    let mut fused: HashMap<String, (f32, Vec<String>)> = HashMap::new();
    let mut first_seen: HashMap<String, usize> = HashMap::new();

    for (source, ids) in rankings {
        for (position, id) in ids.into_iter().enumerate() {
            let next_order = first_seen.len();
            first_seen.entry(id.clone()).or_insert(next_order);
            let entry = fused.entry(id).or_insert((0.0, Vec::new()));
            entry.0 += 1.0 / (RECIPROCAL_RANK_OFFSET + position as f32 + 1.0);
            entry.1.push(source.to_string());
        }
    }

    let mut ranked: Vec<(String, f32, Vec<String>)> = fused
        .into_iter()
        .map(|(id, (score, sources))| (id, score, sources))
        .collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| first_seen[&a.0].cmp(&first_seen[&b.0]))
    });
    ranked.truncate(limit);
    ranked
}

pub(crate) async fn hydrate_ids(
    pool: &SqlitePool,
    ids: Vec<String>,
) -> Result<Vec<SearchedMemory>, String> {
    hydrate(
        pool,
        ids.into_iter().map(|id| (id, 0.0, Vec::new())).collect(),
    )
    .await
}

/// Top-level note blocks a result card can show; one more marks the note as
/// cut. Same rule as `CARD_NOTE_BLOCKS` in `src/lib/db/memories/sql.ts`.
pub const CARD_NOTE_BLOCKS: usize = 15;

/// Result rows are card rows: a note body keeps its first blocks (and its
/// `attrs`), a link payload drops its page text, so a long library never ships
/// whole documents to the grid.
const MEMORY_COLUMNS: &str = r#"m.id, m.type, m.title,
    CASE
      WHEN m.type = 'note' AND json_valid(m.body)
        AND json_type(m.body, '$.content') = 'array'
        AND json_array_length(m.body, '$.content') > 15
      THEN json_set(m.body, '$.content', (
        SELECT json_group_array(json(block.value))
        FROM (SELECT value FROM json_each(m.body, '$.content') ORDER BY key LIMIT 15) block
      ))
      ELSE m.body
    END AS body,
    m.description, m.source_url, m.source_kind,
    CASE
      WHEN m.type = 'link' AND json_valid(m.payload_json)
      THEN json_remove(m.payload_json, '$.readableText')
      ELSE m.payload_json
    END AS payload_json,
    m.created_at, m.updated_at, m.deleted_at, m.is_pinned, m.date_at,
    (SELECT json_object('duration_ms', v.duration_ms, 'waveform', v.waveform)
     FROM voice_meta v WHERE v.memory_id = m.id) AS voice_card_json,
    (SELECT json_group_array(
        json_object(
            'id', a.id,
            'content_hash', a.content_hash,
            'mime_type', a.mime_type,
            'byte_size', a.byte_size,
            'width', a.width,
            'height', a.height,
            'original_name', a.original_name,
            'storage_relpath', a.storage_relpath,
            'created_at', a.created_at
        ))
     FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id
     WHERE ma.memory_id = m.id) AS attachments_json"#;

fn searched_memory(row: &sqlx::sqlite::SqliteRow) -> SearchedMemory {
    let attachments_json: String = row.get("attachments_json");
    SearchedMemory {
        id: row.get("id"),
        memory_type: row.get("type"),
        title: row.get("title"),
        body: row.get("body"),
        description: row.get("description"),
        source_url: row.get("source_url"),
        source_kind: row.get("source_kind"),
        payload_json: row.get("payload_json"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        deleted_at: row.get("deleted_at"),
        is_pinned: row.get("is_pinned"),
        date_at: row.get("date_at"),
        attachments: serde_json::from_str(&attachments_json)
            .unwrap_or(serde_json::Value::Array(Vec::new())),
        voice_card: row
            .get::<Option<&str>, _>("voice_card_json")
            .and_then(|json| serde_json::from_str(json).ok()),
        score: 0.0,
        match_sources: Vec::new(),
    }
}

async fn hydrate(
    pool: &SqlitePool,
    ranked: Vec<(String, f32, Vec<String>)>,
) -> Result<Vec<SearchedMemory>, String> {
    if ranked.is_empty() {
        return Ok(Vec::new());
    }

    let mut by_id: HashMap<String, SearchedMemory> = HashMap::new();
    for chunk in ranked.chunks(500) {
        let sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM memories m
            WHERE m.id IN ({}) AND m.deleted_at IS NULL AND NOT {}",
            placeholders(chunk.len()),
            crate::vault_locks::memory_shows_held_sql("m.id")
        );
        let mut query = sqlx::query(&sql);
        for (id, _, _) in chunk {
            query = query.bind(id.as_str());
        }
        let rows = query
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Failed to load search results: {}", e))?;
        for row in &rows {
            let memory = searched_memory(row);
            by_id.insert(memory.id.clone(), memory);
        }
    }

    Ok(ranked
        .into_iter()
        .filter_map(|(id, score, sources)| {
            by_id.remove(&id).map(|mut memory| {
                memory.score = score;
                memory.match_sources = sources;
                memory
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::date_reader::LocalDates;
    use crate::search::dates::parse_date_value_local;
    use crate::search::grammar::parse_search_text_with;
    use crate::testing::*;
    use crate::vectors::Modality;

    const MODEL: &str = "test:model";

    struct Fixture {
        _dir: tempfile::TempDir,
        pool: SqlitePool,
    }

    async fn fixture() -> Fixture {
        let dir = tempfile::tempdir().expect("temp dir");
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        Fixture { _dir: dir, pool }
    }

    fn blocks_of(text: &str) -> Vec<Block> {
        parse_search_text_with(text, &LocalDates)
            .blocks
            .into_iter()
            .map(|parsed| parsed.block)
            .collect()
    }

    async fn run(
        pool: &SqlitePool,
        index: &VectorIndex,
        text: &str,
        embedding: Option<&[f32]>,
    ) -> SearchOutcome {
        let semantic = embedding.map(|embedding| SemanticQuery {
            model_key: MODEL,
            embedding,
        });
        search_memories(pool, index, &blocks_of(text), semantic, None, None)
            .await
            .expect("search")
    }

    async fn find(
        pool: &SqlitePool,
        index: &VectorIndex,
        query: &str,
        embedding: Option<&[f32]>,
    ) -> Vec<String> {
        let outcome = run(pool, index, query, embedding).await;
        let found = outcome.ids;
        let cards: Vec<String> = outcome
            .memories
            .into_iter()
            .map(|memory| memory.id)
            .collect();
        assert_eq!(
            cards,
            found[..found.len().min(RESULT_CARDS)],
            "cards follow the results"
        );
        found
    }

    async fn find_in(pool: &SqlitePool, query: &str) -> Vec<String> {
        find(pool, &VectorIndex::new(), query, None).await
    }

    #[tokio::test]
    async fn finds_memory_by_title_body_and_description() {
        let f = fixture().await;
        insert_memory(&f.pool, "a", Some("Quarterly budget"), None).await;
        insert_memory(&f.pool, "b", None, Some("remember the lighthouse")).await;
        let index = VectorIndex::new();

        assert_eq!(find(&f.pool, &index, "budget", None).await, ["a"]);
        assert_eq!(find(&f.pool, &index, "lighthouse", None).await, ["b"]);
        assert!(find(&f.pool, &index, "volcano", None).await.is_empty());
    }

    #[tokio::test]
    async fn a_bare_partial_word_finds_the_memory_that_contains_it() {
        let f = fixture().await;
        insert_memory(
            &f.pool,
            "note",
            Some("Morning"),
            Some("Set an alarm for seven"),
        )
        .await;
        insert_memory(
            &f.pool,
            "other",
            Some("Garden"),
            Some("Tomatoes need water"),
        )
        .await;
        let index = VectorIndex::new();

        for prefix in ["a", "al", "ala", "alar", "alarm"] {
            assert_eq!(
                find(&f.pool, &index, prefix, None).await,
                ["note"],
                "{prefix}"
            );
        }
        assert_eq!(find(&f.pool, &index, "alar", None).await, ["note"]);
        assert_eq!(find(&f.pool, &index, "ALAR", None).await, ["note"]);
        assert_eq!(find(&f.pool, &index, "set alar", None).await, ["note"]);
        assert!(find(&f.pool, &index, "alax", None).await.is_empty());
        assert!(find(&f.pool, &index, "larm", None).await.is_empty());
    }

    #[tokio::test]
    async fn a_quoted_word_stays_exact() {
        let f = fixture().await;
        insert_memory(&f.pool, "note", None, Some("Set an alarm for seven")).await;
        let index = VectorIndex::new();

        assert!(find(&f.pool, &index, "\"alar\"", None).await.is_empty());
        assert_eq!(find(&f.pool, &index, "\"alarm\"", None).await, ["note"]);
        assert_eq!(find(&f.pool, &index, "\"an alarm\"", None).await, ["note"]);
        assert!(find(&f.pool, &index, "\"an alar\"", None).await.is_empty());
        assert!(find(&f.pool, &index, "\"alarm for\" alax", None)
            .await
            .is_empty());
        assert_eq!(find(&f.pool, &index, "\"alarm\" sev", None).await, ["note"]);
    }

    #[tokio::test]
    async fn an_exact_word_ranks_above_a_prefix_only_match() {
        let f = fixture().await;
        insert_memory(
            &f.pool,
            "prefix-only",
            Some("alarm alarm alarm"),
            Some("alarm alarm"),
        )
        .await;
        insert_memory(&f.pool, "exact", Some("alar"), None).await;
        let index = VectorIndex::new();

        assert_eq!(
            find(&f.pool, &index, "alar", None).await,
            ["exact", "prefix-only"]
        );
    }

    #[tokio::test]
    async fn word_results_follow_the_fts_rank_inside_exact_and_prefix_matches() {
        let f = fixture().await;
        insert_memory(&f.pool, "one-exact", Some("garden notes"), Some("the gar")).await;
        insert_memory(&f.pool, "many-exact", Some("gar gar"), Some("gar gar gar")).await;
        insert_memory(
            &f.pool,
            "one-prefix",
            None,
            Some("a long garden walk past the river"),
        )
        .await;
        insert_memory(
            &f.pool,
            "many-prefix",
            Some("garden"),
            Some("garlic garden garage"),
        )
        .await;
        insert_memory(&f.pool, "trashed", Some("gar garden"), None).await;
        insert_memory(&f.pool, "unrelated", Some("river"), None).await;
        sqlx::query("UPDATE memories SET deleted_at = 1 WHERE id = 'trashed'")
            .execute(&f.pool)
            .await
            .unwrap();
        let ranked: Vec<String> = sqlx::query_scalar(
            "SELECT memory_id FROM memories_fts WHERE memories_fts MATCH '\"gar\"*'
             AND memory_id != 'trashed'
             ORDER BY (rowid IN (SELECT rowid FROM memories_fts WHERE memories_fts MATCH '\"gar\"')) DESC, rank",
        )
        .fetch_all(&f.pool)
        .await
        .unwrap();

        assert_eq!(ranked.len(), 4);
        assert_eq!(find_in(&f.pool, "gar").await, ranked);
    }

    #[tokio::test]
    async fn a_term_with_no_word_characters_matches_nothing_and_does_not_fail() {
        let f = fixture().await;
        insert_memory(&f.pool, "note", Some("alarm"), None).await;
        let index = VectorIndex::new();

        assert!(find(&f.pool, &index, "\"-\"", None).await.is_empty());
        assert!(find(&f.pool, &index, "!!!", None).await.is_empty());
    }

    #[tokio::test]
    async fn finds_memory_by_text_inside_its_image() {
        let f = fixture().await;
        insert_memory(&f.pool, "scan", None, None).await;
        insert_signal(
            &f.pool,
            "scan",
            "ocr",
            "local:ppocrv6_small",
            serde_json::json!({ "text": "Invoice 4821 due March", "language": null, "confidence": 1.0, "regions": [] }),
        )
        .await;
        let index = VectorIndex::new();

        let hits = search_memories(&f.pool, &index, &blocks_of("invoice"), None, None, None)
            .await
            .expect("search")
            .memories;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "scan");
        assert_eq!(hits[0].match_sources, ["text"]);
    }

    #[tokio::test]
    async fn finds_memory_by_caption_and_requires_every_term() {
        let f = fixture().await;
        insert_memory(&f.pool, "photo", Some("IMG_2041"), None).await;
        insert_signal(
            &f.pool,
            "photo",
            "caption",
            "local:captioner",
            serde_json::json!({ "text": "a red bicycle leaning on a wall", "model": "local:lfm2_vl" }),
        )
        .await;
        let index = VectorIndex::new();

        assert_eq!(find(&f.pool, &index, "bicycle", None).await, ["photo"]);
        assert_eq!(
            find(&f.pool, &index, "IMG_2041 bicycle", None).await,
            ["photo"]
        );
        assert!(find(&f.pool, &index, "bicycle submarine", None)
            .await
            .is_empty());
    }

    #[tokio::test]
    async fn replacing_a_signal_replaces_its_searchable_text() {
        let f = fixture().await;
        insert_memory(&f.pool, "scan", None, None).await;
        insert_signal(
            &f.pool,
            "scan",
            "ocr",
            "p",
            serde_json::json!({ "text": "first reading" }),
        )
        .await;
        sqlx::query("DELETE FROM memory_signals WHERE memory_id = 'scan'")
            .execute(&f.pool)
            .await
            .unwrap();
        insert_signal(
            &f.pool,
            "scan",
            "ocr",
            "p",
            serde_json::json!({ "text": "second reading" }),
        )
        .await;
        let index = VectorIndex::new();

        assert!(find(&f.pool, &index, "first", None).await.is_empty());
        assert_eq!(find(&f.pool, &index, "second", None).await, ["scan"]);
    }

    #[tokio::test]
    async fn semantic_search_survives_a_restart() {
        let f = fixture().await;
        insert_memory(&f.pool, "cat", None, None).await;
        insert_memory(&f.pool, "car", None, None).await;
        insert_embedding(&f.pool, "cat", MODEL, &[1.0, 0.1, 0.0, 0.0]).await;
        insert_embedding(&f.pool, "car", MODEL, &[0.0, 1.0, 0.0, 0.0]).await;

        let before_restart = VectorIndex::new();
        before_restart.ensure_rebuilt(&f.pool).await.unwrap();
        drop(before_restart);

        let after_restart = VectorIndex::new();
        assert_eq!(after_restart.len(MODEL), 0);
        after_restart.ensure_rebuilt(&f.pool).await.unwrap();
        assert_eq!(after_restart.len(MODEL), 2);

        let query = [1.0, 0.0, 0.0, 0.0];
        let hits = search_memories(
            &f.pool,
            &after_restart,
            &blocks_of("feline"),
            Some(SemanticQuery {
                model_key: MODEL,
                embedding: &query,
            }),
            None,
            None,
        )
        .await
        .expect("search")
        .memories;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "cat");
        assert_eq!(hits[0].match_sources, ["semantic_image"]);
    }

    #[tokio::test]
    async fn embeddings_of_an_older_model_version_stay_out_of_the_rebuilt_index() {
        use crate::media::embeddings::{EMBEDDING_MODEL_KEY, MODEL_VERSION};
        let f = fixture().await;
        for (id, version) in [("stale", "older"), ("fresh", MODEL_VERSION)] {
            insert_memory(&f.pool, id, None, None).await;
            insert_embedding(&f.pool, id, EMBEDDING_MODEL_KEY, &launch_vector(&[1.0])).await;
            sqlx::query("UPDATE memory_signals SET version = $1 WHERE memory_id = $2")
                .bind(version)
                .bind(id)
                .execute(&f.pool)
                .await
                .unwrap();
        }

        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();

        let hits = index
            .search(EMBEDDING_MODEL_KEY, &launch_vector(&[1.0]), 5)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].memory_id, "fresh");
    }

    #[tokio::test]
    async fn merges_text_and_semantic_hits_with_shared_hits_first() {
        let f = fixture().await;
        insert_memory(&f.pool, "both", Some("harbor"), None).await;
        insert_memory(&f.pool, "text-only", Some("harbor"), None).await;
        insert_memory(&f.pool, "semantic-only", None, None).await;
        insert_embedding(&f.pool, "both", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        insert_embedding(&f.pool, "semantic-only", MODEL, &[0.9, 0.3, 0.0, 0.0]).await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();

        let ids = find(&f.pool, &index, "harbor", Some(&[1.0, 0.0, 0.0, 0.0])).await;
        assert_eq!(ids.len(), 3);
        assert_eq!(ids[0], "both");
        assert!(ids.contains(&"text-only".to_string()));
        assert!(ids.contains(&"semantic-only".to_string()));
    }

    #[tokio::test]
    async fn tag_filter_narrows_text_results_and_alone_lists_newest_first() {
        let f = fixture().await;
        insert_memory(&f.pool, "old-work", Some("report"), None).await;
        insert_memory(&f.pool, "new-work", Some("budget"), None).await;
        insert_memory(&f.pool, "home", Some("report"), None).await;
        sqlx::query("UPDATE memories SET date_at = 100 WHERE id = 'old-work'")
            .execute(&f.pool)
            .await
            .unwrap();
        sqlx::query("UPDATE memories SET date_at = 200 WHERE id = 'new-work'")
            .execute(&f.pool)
            .await
            .unwrap();
        add_tag(&f.pool, "old-work", "work").await;
        add_tag(&f.pool, "new-work", "work").await;
        add_tag(&f.pool, "new-work", "urgent").await;
        add_tag(&f.pool, "home", "personal").await;
        let index = VectorIndex::new();

        assert_eq!(
            find(&f.pool, &index, "#work", None).await,
            ["new-work", "old-work"]
        );
        assert_eq!(
            find(&f.pool, &index, "#work report", None).await,
            ["old-work"]
        );
        assert_eq!(
            find(&f.pool, &index, "#work #urgent", None).await,
            ["new-work"]
        );
        assert!(find(&f.pool, &index, "#work #personal", None)
            .await
            .is_empty());
        assert_eq!(
            find(&f.pool, &index, "#\"work\"", None).await,
            ["new-work", "old-work"]
        );
    }

    #[tokio::test]
    async fn a_long_answer_lists_every_result_but_ships_cards_only_for_the_first() {
        let f = fixture().await;
        let count = RESULT_CARDS + 30;
        for n in 0..count {
            let id = format!("m{n:03}");
            insert_memory(&f.pool, &id, Some("harbour"), None).await;
            sqlx::query("UPDATE memories SET date_at = ? WHERE id = ?")
                .bind(n as i64)
                .bind(&id)
                .execute(&f.pool)
                .await
                .unwrap();
            add_tag(&f.pool, &id, "coast").await;
        }
        let index = VectorIndex::new();

        for query in ["#coast", "harbour"] {
            let outcome = run(&f.pool, &index, query, None).await;
            assert_eq!(outcome.ids.len(), count, "{query}");
            assert_eq!(outcome.memories.len(), RESULT_CARDS, "{query}");
            for (id, card) in outcome.ids.iter().zip(&outcome.memories) {
                assert_eq!(id, &card.id, "{query}");
            }
        }
        let newest_first: Vec<String> = (0..count).rev().map(|n| format!("m{n:03}")).collect();
        assert_eq!(find_in(&f.pool, "#coast").await, newest_first);
    }

    #[tokio::test]
    async fn tag_filter_applies_to_semantic_hits_too() {
        let f = fixture().await;
        insert_memory(&f.pool, "tagged", None, None).await;
        insert_memory(&f.pool, "untagged", None, None).await;
        insert_embedding(&f.pool, "tagged", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        insert_embedding(&f.pool, "untagged", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        add_tag(&f.pool, "tagged", "pets").await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();

        let ids = find(&f.pool, &index, "#pets feline", Some(&[1.0, 0.0, 0.0, 0.0])).await;
        assert_eq!(ids, ["tagged"]);
    }

    #[tokio::test]
    async fn launch_model_vectors_join_word_and_tag_block_search() {
        use crate::media::embeddings::{EMBEDDING_MODEL_KEY, MODEL_VERSION};
        let f = fixture().await;
        for (id, title, leading) in [
            ("word-and-meaning", Some("harbor"), [1.0, 0.0]),
            ("meaning-only", None, [0.9, 0.3]),
            ("untagged", None, [1.0, 0.0]),
        ] {
            insert_memory(&f.pool, id, title, None).await;
            insert_embedding(&f.pool, id, EMBEDDING_MODEL_KEY, &launch_vector(&leading)).await;
        }
        sqlx::query("UPDATE memory_signals SET version = $1")
            .bind(MODEL_VERSION)
            .execute(&f.pool)
            .await
            .unwrap();
        add_tag(&f.pool, "word-and-meaning", "pets").await;
        add_tag(&f.pool, "meaning-only", "pets").await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();
        let query = launch_vector(&[1.0]);

        let outcome = search_memories(
            &f.pool,
            &index,
            &blocks_of("#pets, harbor"),
            Some(SemanticQuery {
                model_key: EMBEDDING_MODEL_KEY,
                embedding: &query,
            }),
            None,
            None,
        )
        .await
        .unwrap();

        let ids: Vec<String> = outcome.memories.into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["word-and-meaning", "meaning-only"]);
    }

    #[tokio::test]
    async fn deleted_memories_are_excluded_and_forgotten_by_the_index() {
        let f = fixture().await;
        insert_memory(&f.pool, "gone", Some("harbor"), None).await;
        insert_memory(&f.pool, "kept", Some("harbor"), None).await;
        insert_embedding(&f.pool, "gone", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        insert_embedding(&f.pool, "kept", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();
        assert_eq!(index.len(MODEL), 2);

        soft_delete(&f.pool, "gone").await;

        let ids = find(&f.pool, &index, "harbor", Some(&[1.0, 0.0, 0.0, 0.0])).await;
        assert_eq!(ids, ["kept"]);
        assert_eq!(index.len(MODEL), 1);

        let restarted = VectorIndex::new();
        restarted.ensure_rebuilt(&f.pool).await.unwrap();
        assert_eq!(restarted.len(MODEL), 1);
    }

    #[tokio::test]
    async fn tag_filter_finds_a_tag_whatever_its_case() {
        let f = fixture().await;
        insert_memory(&f.pool, "a", Some("report"), None).await;
        insert_memory(&f.pool, "b", Some("budget"), None).await;
        add_tag(&f.pool, "a", "Future").await;
        add_tag(&f.pool, "b", "Música").await;
        let index = VectorIndex::new();

        for query in ["#future", "#FUTURE", "#Future"] {
            assert_eq!(find(&f.pool, &index, query, None).await, ["a"], "{query}");
        }
        assert_eq!(find(&f.pool, &index, "#MÚSICA", None).await, ["b"]);
        assert!(find(&f.pool, &index, "#fut", None).await.is_empty());
    }

    #[tokio::test]
    async fn a_new_embedding_replaces_the_previous_one_of_the_same_memory() {
        let index = VectorIndex::new();
        index
            .upsert(MODEL, Modality::Image, "m", &[1.0, 0.0, 0.0, 0.0])
            .unwrap();
        index
            .upsert(MODEL, Modality::Image, "m", &[0.0, 1.0, 0.0, 0.0])
            .unwrap();

        assert_eq!(index.len(MODEL), 1);
        let near_old = index.search(MODEL, &[1.0, 0.0, 0.0, 0.0], 5).unwrap();
        assert!(near_old.iter().all(|hit| hit.similarity < 0.5));
        let near_new = index.search(MODEL, &[0.0, 1.0, 0.0, 0.0], 5).unwrap();
        assert_eq!(near_new[0].memory_id, "m");
    }

    #[tokio::test]
    async fn models_are_indexed_separately() {
        let index = VectorIndex::new();
        index
            .upsert("model-a", Modality::Image, "m", &[1.0, 0.0, 0.0, 0.0])
            .unwrap();
        index
            .upsert("model-b", Modality::Image, "m", &[1.0, 0.0])
            .unwrap();

        assert_eq!(index.len("model-a"), 1);
        assert_eq!(index.len("model-b"), 1);
        assert_eq!(index.search("model-b", &[1.0, 0.0], 5).unwrap().len(), 1);
        assert!(index.search("model-c", &[1.0, 0.0], 5).unwrap().is_empty());
        assert!(index.search("model-a", &[1.0, 0.0], 5).is_err());
    }

    #[test]
    fn the_floors_keep_every_benchmarked_relevant_pair_and_drop_the_bulk_of_the_rest() {
        for relevant in [0.639, 0.658, 0.712, 0.740] {
            assert!(is_semantic_match(relevant, Modality::Image), "{relevant}");
        }
        for relevant in [0.719, 0.755, 0.772] {
            assert!(is_semantic_match(relevant, Modality::Text), "{relevant}");
        }
        for unrelated in [0.536, 0.596, 0.613, 0.625] {
            assert!(
                !is_semantic_match(unrelated, Modality::Image),
                "{unrelated}"
            );
        }
        for unrelated in [0.558, 0.615, 0.633, 0.65] {
            assert!(!is_semantic_match(unrelated, Modality::Text), "{unrelated}");
        }
    }

    #[test]
    fn notes_need_a_higher_cosine_than_images_to_count_as_a_match() {
        assert!(is_semantic_match(0.64, Modality::Image));
        assert!(!is_semantic_match(0.64, Modality::Text));
    }

    #[test]
    fn rank_fusion_prefers_hits_found_by_several_rankings() {
        let fused = reciprocal_rank_fusion(
            vec![
                ("text", vec!["a".into(), "b".into()]),
                ("semantic_image", vec!["c".into(), "b".into()]),
            ],
            10,
        );
        assert_eq!(fused[0].0, "b");
        assert_eq!(fused[0].2, ["text", "semantic_image"]);
        assert_eq!(fused.len(), 3);
    }

    #[tokio::test]
    async fn search_results_carry_attachments_for_the_grid() {
        let f = fixture().await;
        insert_memory(&f.pool, "pic", Some("harbor"), None).await;
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('att', 'h', 'image/png', 3, 'ab/h.png')",
        )
        .execute(&f.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('pic', 'att')",
        )
        .execute(&f.pool)
        .await
        .unwrap();
        let index = VectorIndex::new();

        let hits = search_memories(&f.pool, &index, &blocks_of("harbor"), None, None, None)
            .await
            .unwrap()
            .memories;
        assert_eq!(hits[0].attachments[0]["id"], "att");
        assert_eq!(hits[0].attachments[0]["mime_type"], "image/png");
        assert_eq!(hits[0].memory_type, "note");
    }

    const EDITOR_KEYS: [&str; 5] = ["ty", "con", "para", "tex", "doc"];

    fn editor_document(words: &[&str]) -> String {
        let paragraphs: Vec<serde_json::Value> = words
            .iter()
            .map(|word| {
                serde_json::json!({
                    "type": "paragraph",
                    "attrs": { "textAlign": "left" },
                    "content": [{
                        "type": "text",
                        "text": word,
                        "marks": [{ "type": "bold", "attrs": { "text": "markword" } }]
                    }]
                })
            })
            .collect();
        serde_json::json!({
            "type": "doc",
            "attrs": { "fontFamily": "serif" },
            "content": paragraphs
        })
        .to_string()
    }

    #[tokio::test]
    async fn a_long_note_comes_back_as_its_first_card_blocks_and_a_link_without_page_text() {
        let f = fixture().await;
        let block = |n: usize| {
            serde_json::json!({
                "type": "paragraph",
                "attrs": { "textAlign": "left" },
                "content": [{ "type": "text", "text": format!("harbour line {n}") }]
            })
        };
        let long = serde_json::json!({
            "type": "doc",
            "attrs": { "fontFamily": "serif" },
            "content": (0..40).map(block).collect::<Vec<_>>()
        });
        let short = serde_json::json!({
            "type": "doc",
            "content": (0..CARD_NOTE_BLOCKS).map(block).collect::<Vec<_>>()
        });
        insert_memory(&f.pool, "long", None, Some(&long.to_string())).await;
        insert_memory(&f.pool, "short", None, Some(&short.to_string())).await;
        sqlx::query(
            "INSERT INTO memories (id, type, title, payload_json) VALUES ('link', 'link', 'harbour page', ?)",
        )
        .bind(serde_json::json!({ "title": "Harbour", "readableText": "the whole page" }).to_string())
        .execute(&f.pool)
        .await
        .unwrap();

        for query in ["harbour", "type:note", "type:link"] {
            let outcome = run(&f.pool, &VectorIndex::new(), query, None).await;
            for memory in outcome.memories {
                match memory.id.as_str() {
                    "long" => {
                        let body: serde_json::Value =
                            serde_json::from_str(memory.body.as_deref().unwrap()).unwrap();
                        let mut expected = long.clone();
                        expected["content"] = serde_json::Value::Array(
                            long["content"].as_array().unwrap()[..CARD_NOTE_BLOCKS].to_vec(),
                        );
                        assert_eq!(body, expected, "{query}");
                    }
                    "short" => assert_eq!(memory.body.as_deref(), Some(short.to_string().as_str())),
                    "link" => {
                        let payload: serde_json::Value =
                            serde_json::from_str(memory.payload_json.as_deref().unwrap()).unwrap();
                        assert_eq!(
                            payload,
                            serde_json::json!({ "title": "Harbour" }),
                            "{query}"
                        );
                    }
                    other => panic!("unexpected {other}"),
                }
            }
        }
    }

    #[tokio::test]
    async fn fts_rows_follow_their_memory_by_key_through_every_write() {
        let f = fixture().await;
        insert_memory(&f.pool, "a", Some("first harbour"), Some("plain body")).await;
        insert_memory(&f.pool, "b", Some("second"), None).await;
        let key = |id: &'static str| {
            let pool = f.pool.clone();
            async move {
                sqlx::query_scalar::<_, i64>(
                    "SELECT fts.rowid FROM memories_fts fts JOIN memory_fts_keys k ON k.fts_rowid = fts.rowid WHERE k.memory_id = ? AND fts.memory_id = ?",
                )
                .bind(id)
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        let before = key("a").await;
        sqlx::query(
            "UPDATE memories SET is_pinned = 1, date_at = 5, deleted_at = NULL WHERE id = 'a'",
        )
        .execute(&f.pool)
        .await
        .unwrap();
        assert_eq!(
            key("a").await,
            before,
            "pinning or dating does not re-index"
        );

        sqlx::query("UPDATE memories SET title = 'renamed lighthouse' WHERE id = 'a'")
            .execute(&f.pool)
            .await
            .unwrap();
        assert_eq!(find_in(&f.pool, "lighthouse").await, ["a"]);
        assert!(find_in(&f.pool, "harbour").await.is_empty());

        insert_signal(
            &f.pool,
            "b",
            "ocr",
            "ocr",
            serde_json::json!({ "text": "receipt total" }),
        )
        .await;
        assert_eq!(find_in(&f.pool, "receipt").await, ["b"]);
        sqlx::query("DELETE FROM memory_signals WHERE memory_id = 'b'")
            .execute(&f.pool)
            .await
            .unwrap();
        assert!(find_in(&f.pool, "receipt").await.is_empty());

        sqlx::query("UPDATE memories SET id = 'c' WHERE id = 'a'")
            .execute(&f.pool)
            .await
            .unwrap();
        assert_eq!(find_in(&f.pool, "lighthouse").await, ["c"]);
        key("c").await;

        sqlx::query("DELETE FROM memories")
            .execute(&f.pool)
            .await
            .unwrap();
        let left: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM memories_fts), (SELECT count(*) FROM memory_fts_keys)",
        )
        .fetch_one(&f.pool)
        .await
        .unwrap();
        assert_eq!(left, (0, 0));
    }

    async fn indexed_body(pool: &SqlitePool, id: &str) -> String {
        sqlx::query_scalar("SELECT body FROM memories_fts WHERE memory_id = ?")
            .bind(id)
            .fetch_one(pool)
            .await
            .expect("indexed body")
    }

    async fn add_space(pool: &SqlitePool, id: &str, members: &[&str]) {
        sqlx::query("INSERT INTO spaces (id, name, slug) VALUES (?, ?, ?)")
            .bind(id)
            .bind(id)
            .bind(id)
            .execute(pool)
            .await
            .expect("insert space");
        for member in members {
            sqlx::query("INSERT INTO space_memories (space_id, memory_id) VALUES (?, ?)")
                .bind(id)
                .bind(*member)
                .execute(pool)
                .await
                .expect("insert space member");
        }
    }

    #[tokio::test]
    async fn the_index_holds_the_text_of_a_note_and_none_of_its_json() {
        let f = fixture().await;
        insert_memory(
            &f.pool,
            "note",
            None,
            Some(&editor_document(&["harbor", "lantern"])),
        )
        .await;
        let index = VectorIndex::new();

        for key in EDITOR_KEYS {
            assert!(find(&f.pool, &index, key, None).await.is_empty(), "{key}");
        }
        for key in [
            "type",
            "content",
            "paragraph",
            "text",
            "doc",
            "marks",
            "bold",
        ] {
            assert!(find(&f.pool, &index, key, None).await.is_empty(), "{key}");
        }
        for word in ["serif", "left", "markword"] {
            assert!(find(&f.pool, &index, word, None).await.is_empty(), "{word}");
        }
        for query in ["harbor", "har", "lantern", "lan"] {
            assert_eq!(
                find(&f.pool, &index, query, None).await,
                ["note"],
                "{query}"
            );
        }
        assert_eq!(indexed_body(&f.pool, "note").await, "harbor lantern");
    }

    #[tokio::test]
    async fn a_note_whose_text_holds_a_json_word_is_found_by_it() {
        let f = fixture().await;
        insert_memory(&f.pool, "plain", None, Some(&editor_document(&["harbor"]))).await;
        insert_memory(
            &f.pool,
            "typed",
            None,
            Some(&editor_document(&["a typewriter content"])),
        )
        .await;
        let index = VectorIndex::new();

        assert_eq!(find(&f.pool, &index, "ty", None).await, ["typed"]);
        assert_eq!(find(&f.pool, &index, "con", None).await, ["typed"]);
    }

    #[tokio::test]
    async fn updating_a_note_rewrites_its_index_row_the_same_way() {
        let f = fixture().await;
        insert_memory(&f.pool, "note", None, Some(&editor_document(&["harbor"]))).await;
        let index = VectorIndex::new();

        sqlx::query("UPDATE memories SET body = ? WHERE id = 'note'")
            .bind(editor_document(&["lantern", "keeper"]))
            .execute(&f.pool)
            .await
            .unwrap();

        assert_eq!(indexed_body(&f.pool, "note").await, "lantern keeper");
        assert!(find(&f.pool, &index, "harbor", None).await.is_empty());
        assert_eq!(find(&f.pool, &index, "kee", None).await, ["note"]);
        for key in EDITOR_KEYS {
            assert!(find(&f.pool, &index, key, None).await.is_empty(), "{key}");
        }
    }

    #[tokio::test]
    async fn a_body_that_is_not_a_json_object_or_array_is_indexed_unchanged() {
        let f = fixture().await;
        let bodies = [
            ("plain", "Set an alarm: {\"type\" is a word}"),
            ("number", "42"),
            ("quoted", "\"content paragraph\""),
            ("broken", "{\"type\":\"doc\",\"content\":"),
            ("empty", ""),
        ];
        for (id, body) in bodies {
            insert_memory(&f.pool, id, None, Some(body)).await;
            assert_eq!(indexed_body(&f.pool, id).await, body, "{id}");
        }
        let index = VectorIndex::new();
        assert_eq!(find(&f.pool, &index, "alar", None).await, ["plain"]);
        assert_eq!(find(&f.pool, &index, "para", None).await, ["quoted"]);

        insert_memory(&f.pool, "none", None, None).await;
        let missing: Option<String> =
            sqlx::query_scalar("SELECT body FROM memories_fts WHERE memory_id = 'none'")
                .fetch_one(&f.pool)
                .await
                .unwrap();
        assert!(missing.is_none());
    }

    #[tokio::test]
    async fn a_document_without_text_nodes_indexes_nothing_and_arrays_are_walked() {
        let f = fixture().await;
        insert_memory(
            &f.pool,
            "empty",
            None,
            Some("{\"type\":\"doc\",\"content\":[]}"),
        )
        .await;
        insert_memory(
            &f.pool,
            "array",
            None,
            Some(
                "[{\"type\":\"text\",\"text\":\"first\"},{\"type\":\"text\",\"text\":\"second\"}]",
            ),
        )
        .await;

        assert_eq!(indexed_body(&f.pool, "empty").await, "");
        assert_eq!(indexed_body(&f.pool, "array").await, "first second");
    }

    #[tokio::test]
    async fn nested_content_is_walked_in_document_order() {
        let f = fixture().await;
        let body = serde_json::json!({
            "type": "doc",
            "content": [
                { "type": "bulletList", "content": [
                    { "type": "listItem", "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "one" }] }
                    ]},
                    { "type": "listItem", "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "two" }] }
                    ]}
                ]},
                { "type": "paragraph", "content": [{ "type": "text", "text": "three" }] }
            ]
        })
        .to_string();
        insert_memory(&f.pool, "list", None, Some(&body)).await;

        assert_eq!(indexed_body(&f.pool, "list").await, "one two three");
    }

    const ATTACHMENT_ID: &str = "9f2c41d0-7b1e-4c55-8a3d-0e6b2f4a1c77";

    fn chip_document() -> String {
        serde_json::json!({
            "type": "doc",
            "attrs": { "fontFamily": "serif" },
            "content": [
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "Filing" },
                    { "type": "tagChip", "attrs": { "name": "dentist-visit" } },
                    { "type": "dateChip", "attrs": { "label": "Oct 27, 2026", "date": "2026-10-27" } },
                    { "type": "dateChip", "attrs": { "label": null, "date": "2031-02-14" } }
                ]},
                { "type": "fileAttachment", "attrs": {
                    "attachmentId": ATTACHMENT_ID,
                    "fileName": "tax-return.pdf",
                    "fileSize": 48213,
                    "mimeType": "application/pdf"
                }}
            ]
        })
        .to_string()
    }

    #[tokio::test]
    async fn a_note_is_found_by_the_words_its_chips_show() {
        let f = fixture().await;
        insert_memory(&f.pool, "chips", None, Some(&chip_document())).await;
        insert_memory(&f.pool, "other", None, Some(&editor_document(&["harbor"]))).await;
        let index = VectorIndex::new();

        for query in [
            "tax",
            "return",
            "pdf",
            "retu",
            "tax-return.pdf",
            "dentist",
            "dent",
            "visit",
            "oct",
            "27",
            "2026",
            "2031",
            "02",
            "14",
            "filing",
        ] {
            assert_eq!(
                find(&f.pool, &index, query, None).await,
                ["chips"],
                "{query}"
            );
        }
        assert!(find(&f.pool, &index, "october", None).await.is_empty());
    }

    #[tokio::test]
    async fn nothing_but_the_visible_words_of_a_chip_is_indexed() {
        let f = fixture().await;
        insert_memory(&f.pool, "chips", None, Some(&chip_document())).await;
        let index = VectorIndex::new();

        for query in [
            ATTACHMENT_ID,
            "9f2c41d0",
            "0e6b2f4a1c77",
            "application",
            "48213",
            "482",
            "type",
            "ty",
            "con",
            "para",
            "tex",
            "doc",
            "attrs",
            "fileName",
            "fileAttachment",
            "file",
            "attachmentId",
            "mimeType",
            "tagChip",
            "dateChip",
            "name",
            "label",
            "serif",
        ] {
            assert!(
                find(&f.pool, &index, query, None).await.is_empty(),
                "{query}"
            );
        }
        assert_eq!(
            indexed_body(&f.pool, "chips").await,
            "Filing dentist-visit Oct 27, 2026 2031-02-14 tax-return.pdf"
        );
    }

    #[tokio::test]
    async fn chips_outside_the_content_path_and_of_other_types_stay_out_of_the_index() {
        let f = fixture().await;
        let body = serde_json::json!({
            "type": "doc",
            "attrs": { "fileName": "attrsroot.txt", "name": "attrsname" },
            "content": [
                { "type": "paragraph", "attrs": { "fileName": "paragraphfile.txt", "label": "paragraphlabel" },
                  "content": [
                    { "type": "text", "text": "visible", "marks": [
                        { "type": "link", "attrs": { "name": "markname", "label": "marklabel" } }
                    ]},
                    { "type": "tagChip", "attrs": { "name": 7 } },
                    { "type": "dateChip", "attrs": { "label": "", "date": "2030-05-06" } },
                    { "type": "mention", "attrs": { "name": "mentionname", "label": "mentionlabel" } }
                ]},
                { "type": "fileAttachment", "attrs": { "fileName": null } },
                { "type": "fileAttachment" }
            ],
            "other": [{ "type": "tagChip", "attrs": { "name": "sidebranch" } }]
        })
        .to_string();
        insert_memory(&f.pool, "note", None, Some(&body)).await;
        let index = VectorIndex::new();

        assert_eq!(indexed_body(&f.pool, "note").await, "visible 2030-05-06");
        for query in [
            "attrsroot",
            "attrsname",
            "paragraphfile",
            "paragraphlabel",
            "markname",
            "marklabel",
            "mentionname",
            "mentionlabel",
            "sidebranch",
        ] {
            assert!(
                find(&f.pool, &index, query, None).await.is_empty(),
                "{query}"
            );
        }
        assert_eq!(find(&f.pool, &index, "2030", None).await, ["note"]);
    }

    #[tokio::test]
    async fn updating_a_note_rewrites_the_chip_words_of_its_index_row() {
        let f = fixture().await;
        insert_memory(&f.pool, "note", None, Some(&chip_document())).await;
        let index = VectorIndex::new();

        sqlx::query("UPDATE memories SET body = ? WHERE id = 'note'")
            .bind(editor_document(&["harbor"]))
            .execute(&f.pool)
            .await
            .unwrap();

        for query in ["tax", "pdf", "dentist", "oct"] {
            assert!(
                find(&f.pool, &index, query, None).await.is_empty(),
                "{query}"
            );
        }
        assert_eq!(find(&f.pool, &index, "harb", None).await, ["note"]);
    }

    #[tokio::test]
    async fn a_scoped_search_finds_a_member_ranked_past_the_limit_and_no_outsider() {
        let f = fixture().await;
        for id in ["out-1", "out-2", "out-3"] {
            insert_memory(
                &f.pool,
                id,
                Some("harbor harbor harbor"),
                Some("harbor harbor"),
            )
            .await;
        }
        insert_memory(&f.pool, "member", Some("harbor"), None).await;
        insert_memory(&f.pool, "other-member", Some("garden"), None).await;
        add_space(&f.pool, "coast", &["member", "other-member"]).await;
        let index = VectorIndex::new();
        let query = blocks_of("harbor");

        let unscoped = search_memories(&f.pool, &index, &query, None, Some(2), None)
            .await
            .unwrap()
            .memories;
        assert!(unscoped.iter().all(|memory| memory.id != "member"));

        let scoped = search_memories(&f.pool, &index, &query, None, Some(2), Some("coast"))
            .await
            .unwrap()
            .memories;
        let ids: Vec<&str> = scoped.iter().map(|memory| memory.id.as_str()).collect();
        assert_eq!(ids, ["member"]);

        let partial = blocks_of("harb");
        let scoped = search_memories(&f.pool, &index, &partial, None, Some(2), Some("coast"))
            .await
            .unwrap()
            .memories;
        assert_eq!(scoped.len(), 1);
        assert_eq!(scoped[0].id, "member");

        let none = search_memories(&f.pool, &index, &query, None, None, Some("missing"))
            .await
            .unwrap()
            .memories;
        assert!(none.is_empty());
    }

    #[tokio::test]
    async fn a_scoped_search_applies_tag_filters_inside_the_space() {
        let f = fixture().await;
        insert_memory(&f.pool, "in-tagged", Some("harbor"), None).await;
        insert_memory(&f.pool, "in-plain", Some("harbor"), None).await;
        insert_memory(&f.pool, "out-tagged", Some("harbor"), None).await;
        add_tag(&f.pool, "in-tagged", "pets").await;
        add_tag(&f.pool, "out-tagged", "pets").await;
        add_space(&f.pool, "coast", &["in-tagged", "in-plain"]).await;
        let index = VectorIndex::new();

        let hits = search_memories(
            &f.pool,
            &index,
            &blocks_of("#pets harbor"),
            None,
            None,
            Some("coast"),
        )
        .await
        .unwrap()
        .memories;
        let ids: Vec<&str> = hits.iter().map(|memory| memory.id.as_str()).collect();
        assert_eq!(ids, ["in-tagged"]);

        let only_tag = search_memories(
            &f.pool,
            &index,
            &blocks_of("#pets"),
            None,
            Some(1),
            Some("coast"),
        )
        .await
        .unwrap()
        .memories;
        assert_eq!(only_tag.len(), 1);
        assert_eq!(only_tag[0].id, "in-tagged");
    }

    #[tokio::test]
    async fn a_scoped_search_finds_a_member_the_semantic_limit_would_cut() {
        let f = fixture().await;
        for id in ["out-1", "out-2", "out-3"] {
            insert_memory(&f.pool, id, None, None).await;
            insert_embedding(&f.pool, id, MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        }
        insert_memory(&f.pool, "member", None, None).await;
        insert_embedding(&f.pool, "member", MODEL, &[0.9, 0.1, 0.0, 0.0]).await;
        add_space(&f.pool, "coast", &["member"]).await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();
        let embedding = [1.0, 0.0, 0.0, 0.0];
        let semantic = || SemanticQuery {
            model_key: MODEL,
            embedding: &embedding,
        };
        let query = blocks_of("anything");

        let unscoped = search_memories(&f.pool, &index, &query, Some(semantic()), Some(1), None)
            .await
            .unwrap()
            .memories;
        assert!(unscoped.iter().all(|memory| memory.id != "member"));

        let scoped = search_memories(
            &f.pool,
            &index,
            &query,
            Some(semantic()),
            Some(1),
            Some("coast"),
        )
        .await
        .unwrap()
        .memories;
        let ids: Vec<&str> = scoped.iter().map(|memory| memory.id.as_str()).collect();
        assert_eq!(ids, ["member"]);
    }

    async fn insert_typed(pool: &SqlitePool, id: &str, memory_type: &str, title: &str) {
        sqlx::query("INSERT INTO memories (id, type, title) VALUES (?, ?, ?)")
            .bind(id)
            .bind(memory_type)
            .bind(title)
            .execute(pool)
            .await
            .expect("insert typed memory");
    }

    async fn set_date(pool: &SqlitePool, id: &str, date_at: i64) {
        sqlx::query("UPDATE memories SET date_at = ? WHERE id = ?")
            .bind(date_at)
            .bind(id)
            .execute(pool)
            .await
            .expect("set date");
    }

    async fn attach(pool: &SqlitePool, memory_id: &str, mime: &str) {
        let attachment_id = format!("att-{memory_id}");
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES (?, ?, ?, 1, 'x')",
        )
        .bind(&attachment_id)
        .bind(&attachment_id)
        .bind(mime)
        .execute(pool)
        .await
        .expect("insert attachment");
        sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES (?, ?)")
            .bind(memory_id)
            .bind(&attachment_id)
            .execute(pool)
            .await
            .expect("link attachment");
    }

    async fn add_task(pool: &SqlitePool, memory_id: &str, state: &str, deleted: bool) {
        sqlx::query(
            "INSERT INTO memory_task_items (id, memory_id, position, text, state, deleted_at) VALUES (lower(hex(randomblob(8))), ?, 0, 'task', ?, ?)",
        )
        .bind(memory_id)
        .bind(state)
        .bind(deleted.then_some(1_i64))
        .execute(pool)
        .await
        .expect("insert task");
    }

    async fn add_schedule(
        pool: &SqlitePool,
        memory_id: &str,
        kind: &str,
        mode: &str,
        enabled: bool,
    ) {
        sqlx::query(
            "INSERT INTO memory_schedules (memory_id, kind, enabled, mode, channel) VALUES (?, ?, ?, ?, 'local')",
        )
        .bind(memory_id)
        .bind(kind)
        .bind(enabled)
        .bind(mode)
        .execute(pool)
        .await
        .expect("insert schedule");
    }

    fn sorted(mut ids: Vec<String>) -> Vec<String> {
        ids.sort();
        ids
    }

    #[tokio::test]
    async fn filter_only_search_lists_by_memory_date_then_id_not_by_save_time() {
        let f = fixture().await;
        for id in ["a", "b", "c", "d"] {
            insert_memory(&f.pool, id, Some("x"), None).await;
            add_tag(&f.pool, id, "all").await;
        }
        for (id, saved, dated) in [
            ("a", 400, 100),
            ("b", 300, 200),
            ("c", 200, 300),
            ("d", 100, 300),
        ] {
            sqlx::query("UPDATE memories SET created_at = ?, date_at = ? WHERE id = ?")
                .bind(saved)
                .bind(dated)
                .bind(id)
                .execute(&f.pool)
                .await
                .unwrap();
        }

        assert_eq!(find_in(&f.pool, "#all").await, ["d", "c", "b", "a"]);
        assert_eq!(find_in(&f.pool, "-#nothing").await, ["d", "c", "b", "a"]);
    }

    #[tokio::test]
    async fn a_negated_tag_keeps_every_memory_without_it() {
        let f = fixture().await;
        for id in ["work", "both", "home", "bare"] {
            insert_memory(&f.pool, id, Some("report"), None).await;
        }
        add_tag(&f.pool, "work", "Work").await;
        add_tag(&f.pool, "both", "work").await;
        add_tag(&f.pool, "both", "urgent").await;
        add_tag(&f.pool, "home", "personal").await;

        assert_eq!(sorted(find_in(&f.pool, "-#work").await), ["bare", "home"]);
        assert_eq!(
            sorted(find_in(&f.pool, "-#WORK report").await),
            ["bare", "home"]
        );
        assert_eq!(find_in(&f.pool, "#work, -#urgent").await, ["work"]);
        assert!(find_in(&f.pool, "#work, -#work").await.is_empty());
    }

    #[tokio::test]
    async fn an_automatic_tag_filters_like_a_user_tag() {
        let f = fixture().await;
        insert_memory(&f.pool, "auto", None, None).await;
        insert_memory(&f.pool, "plain", None, None).await;
        sqlx::query(
            "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by, confidence) VALUES ('auto', 'Harbor', 'harbor', 'auto', 0.9)",
        )
        .execute(&f.pool)
        .await
        .unwrap();

        assert_eq!(find_in(&f.pool, "#harbor").await, ["auto"]);
        assert_eq!(find_in(&f.pool, "-#harbor").await, ["plain"]);
    }

    #[tokio::test]
    async fn type_filters_follow_the_decided_groups() {
        let f = fixture().await;
        for (id, kind) in [
            ("note", "note"),
            ("link", "link"),
            ("image", "image"),
            ("video", "video"),
            ("file", "file"),
            ("document", "document"),
            ("voice", "voice"),
            ("audio", "audio"),
            ("counter", "counter"),
        ] {
            insert_typed(&f.pool, id, kind, "x").await;
        }
        insert_typed(&f.pool, "pdf-file", "file", "x").await;
        attach(&f.pool, "pdf-file", "application/pdf").await;
        insert_typed(&f.pool, "png-file", "file", "x").await;
        attach(&f.pool, "png-file", "image/png").await;

        let cases: [(&str, &[&str]); 9] = [
            ("type:note", &["note"]),
            ("type:photo", &["image"]),
            ("type:image", &["image"]),
            ("type:file", &["document", "file", "pdf-file", "png-file"]),
            ("type:voice", &["audio", "voice"]),
            ("type:audio", &["audio", "voice"]),
            ("type:pdf", &["pdf-file"]),
            ("type:link", &["link"]),
            ("type:counter", &["counter"]),
        ];
        for (query, expected) in cases {
            assert_eq!(sorted(find_in(&f.pool, query).await), expected, "{query}");
        }
    }

    #[tokio::test]
    async fn a_negated_type_keeps_every_other_type() {
        let f = fixture().await;
        insert_typed(&f.pool, "note", "note", "x").await;
        insert_typed(&f.pool, "image", "image", "x").await;
        insert_typed(&f.pool, "doc", "file", "x").await;
        insert_typed(&f.pool, "pdf", "file", "x").await;
        attach(&f.pool, "pdf", "application/pdf").await;

        assert_eq!(
            sorted(find_in(&f.pool, "-type:image").await),
            ["doc", "note", "pdf"]
        );
        assert_eq!(
            sorted(find_in(&f.pool, "-type:pdf").await),
            ["doc", "image", "note"]
        );
        assert_eq!(find_in(&f.pool, "type:file, -type:pdf").await, ["doc"]);
        assert_eq!(
            sorted(find_in(&f.pool, "not:type:file").await),
            ["image", "note"]
        );
    }

    fn month_bounds(text: &str) -> (i64, i64) {
        match parse_date_value_local(text) {
            DateParse::Complete { reading, .. } => (reading.from_ms, reading.to_ms),
            other => panic!("{text} is not a complete date: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_date_block_keeps_memories_inside_its_local_range_only() {
        let f = fixture().await;
        let (from, to) = month_bounds("2022-03");
        for (id, date_at) in [
            ("before", from - 1),
            ("first-instant", from),
            ("last-instant", to - 1),
            ("after", to),
        ] {
            insert_memory(&f.pool, id, Some("x"), None).await;
            set_date(&f.pool, id, date_at).await;
        }

        assert_eq!(
            sorted(find_in(&f.pool, "@2022-03").await),
            ["first-instant", "last-instant"]
        );
        assert_eq!(
            sorted(find_in(&f.pool, "-@2022-03").await),
            ["after", "before"]
        );
        assert_eq!(find_in(&f.pool, "@2022").await.len(), 4);
        assert_eq!(find_in(&f.pool, "@2022-02").await, ["before"]);
    }

    #[tokio::test]
    async fn a_date_block_filters_on_the_memory_date_and_not_on_the_save_time() {
        let f = fixture().await;
        let (from, to) = month_bounds("2022-03");
        insert_memory(&f.pool, "photo", Some("x"), None).await;
        insert_memory(&f.pool, "saved-then", Some("x"), None).await;
        sqlx::query("UPDATE memories SET created_at = 5, date_at = ? WHERE id = 'photo'")
            .bind(from + 1)
            .execute(&f.pool)
            .await
            .unwrap();
        sqlx::query("UPDATE memories SET created_at = ?, date_at = 5 WHERE id = 'saved-then'")
            .bind(from + 1)
            .execute(&f.pool)
            .await
            .unwrap();
        assert!(to > from);

        assert_eq!(find_in(&f.pool, "@2022-03").await, ["photo"]);
    }

    #[tokio::test]
    async fn a_date_word_range_covers_today_and_nothing_else() {
        let f = fixture().await;
        let (from, to) = month_bounds("today");
        insert_memory(&f.pool, "today", Some("x"), None).await;
        set_date(&f.pool, "today", from + 1000).await;
        insert_memory(&f.pool, "yesterday", Some("x"), None).await;
        set_date(&f.pool, "yesterday", from - 1000).await;
        insert_memory(&f.pool, "tomorrow", Some("x"), None).await;
        set_date(&f.pool, "tomorrow", to + 1000).await;

        assert_eq!(find_in(&f.pool, "@today").await, ["today"]);
        assert_eq!(find_in(&f.pool, "@yesterday").await, ["yesterday"]);
    }

    #[tokio::test]
    async fn a_date_block_that_is_not_a_finished_date_is_an_error_not_a_filter() {
        let f = fixture().await;
        insert_memory(&f.pool, "m", Some("x"), None).await;
        let index = VectorIndex::new();

        for text in ["@2022-0", "@2022-02-30", "@nonsense"] {
            let result = search_memories(&f.pool, &index, &blocks_of(text), None, None, None).await;
            assert!(result.is_err(), "{text}");
        }
        let negated =
            search_memories(&f.pool, &index, &blocks_of("-@2022-0"), None, None, None).await;
        assert!(negated.is_err());
    }

    #[tokio::test]
    async fn has_tasks_counts_live_task_items_only() {
        let f = fixture().await;
        for id in ["open", "done", "gone", "none", "mixed"] {
            insert_memory(&f.pool, id, Some("x"), None).await;
        }
        add_task(&f.pool, "open", "pending", false).await;
        add_task(&f.pool, "done", "completed", false).await;
        add_task(&f.pool, "done", "canceled", false).await;
        add_task(&f.pool, "gone", "pending", true).await;
        add_task(&f.pool, "mixed", "completed", false).await;
        add_task(&f.pool, "mixed", "pending", false).await;

        assert_eq!(
            sorted(find_in(&f.pool, "has:tasks").await),
            ["done", "mixed", "open"]
        );
        assert_eq!(
            sorted(find_in(&f.pool, "has:open-tasks").await),
            ["mixed", "open"]
        );
        assert_eq!(
            sorted(find_in(&f.pool, "-has:tasks").await),
            ["gone", "none"]
        );
        assert_eq!(
            sorted(find_in(&f.pool, "has:tasks, -has:open-tasks").await),
            ["done"]
        );
    }

    #[tokio::test]
    async fn has_repeat_means_an_enabled_recurring_schedule_and_a_todo_reset_counts() {
        let f = fixture().await;
        for id in ["weekly", "reset", "once", "paused", "none"] {
            insert_memory(&f.pool, id, Some("x"), None).await;
        }
        add_schedule(&f.pool, "weekly", "reminder", "recurring", true).await;
        add_schedule(&f.pool, "reset", "todo_reset", "recurring", true).await;
        add_schedule(&f.pool, "once", "reminder", "once", true).await;
        add_schedule(&f.pool, "paused", "reminder", "recurring", false).await;

        assert_eq!(
            sorted(find_in(&f.pool, "has:repeat").await),
            ["reset", "weekly"]
        );
        assert_eq!(
            sorted(find_in(&f.pool, "-has:repeat").await),
            ["none", "once", "paused"]
        );
    }

    #[tokio::test]
    async fn every_block_must_hold_for_a_memory_to_match() {
        let f = fixture().await;
        let (from, _) = month_bounds("2022-03");
        for (id, kind, tag, date_at) in [
            ("hit", "image", "coast", from + 10),
            ("wrong-type", "note", "coast", from + 10),
            ("wrong-tag", "image", "city", from + 10),
            ("wrong-date", "image", "coast", from - 10),
        ] {
            insert_typed(&f.pool, id, kind, "sailboat").await;
            add_tag(&f.pool, id, tag).await;
            set_date(&f.pool, id, date_at).await;
        }
        add_task(&f.pool, "hit", "pending", false).await;

        assert_eq!(
            find_in(
                &f.pool,
                "#coast, type:image, @2022-03, has:open-tasks, sailboat"
            )
            .await,
            ["hit"]
        );
        assert_eq!(
            find_in(&f.pool, "#coast, type:image, @2022-03, sailboat").await,
            ["hit"]
        );
        assert!(find_in(
            &f.pool,
            "#coast, type:image, @2022-03, has:open-tasks, volcano"
        )
        .await
        .is_empty());
    }

    #[tokio::test]
    async fn a_negated_word_removes_matches_and_is_not_a_search_on_its_own() {
        let f = fixture().await;
        insert_memory(&f.pool, "lighthouse", Some("lighthouse keeper"), None).await;
        insert_memory(&f.pool, "harbor", Some("harbor lights"), None).await;
        insert_memory(&f.pool, "garden", Some("tomatoes"), None).await;

        assert_eq!(sorted(find_in(&f.pool, "-light").await), ["garden"]);
        assert_eq!(find_in(&f.pool, "keeper, -harbor").await, ["lighthouse"]);
        assert_eq!(
            sorted(find_in(&f.pool, "-\"harbor\"").await),
            ["garden", "lighthouse"]
        );
        assert!(find_in(&f.pool, "light, -light").await.is_empty());
    }

    #[tokio::test]
    async fn a_negated_word_excludes_by_prefix_and_a_negated_quoted_word_does_not() {
        let f = fixture().await;
        insert_memory(&f.pool, "lighthouse", Some("lighthouse keeper"), None).await;
        insert_memory(&f.pool, "lights", Some("harbor lights"), None).await;
        insert_memory(&f.pool, "bulb", Some("light bulb"), None).await;
        insert_memory(&f.pool, "garden", Some("tomatoes"), None).await;

        assert_eq!(sorted(find_in(&f.pool, "-lig").await), ["garden"]);
        assert_eq!(sorted(find_in(&f.pool, "-light").await), ["garden"]);
        assert_eq!(
            sorted(find_in(&f.pool, "-\"light\"").await),
            ["garden", "lighthouse", "lights"]
        );
        assert_eq!(
            sorted(find_in(&f.pool, "-\"lights\"").await),
            ["bulb", "garden", "lighthouse"]
        );
    }

    #[tokio::test]
    async fn a_negated_word_removes_semantic_hits_too() {
        let f = fixture().await;
        insert_memory(&f.pool, "text-and-meaning", Some("sunset harbor"), None).await;
        insert_memory(&f.pool, "meaning-harbor", Some("harbors at night"), None).await;
        insert_memory(&f.pool, "meaning-quiet", Some("quiet bay"), None).await;
        for id in ["text-and-meaning", "meaning-harbor", "meaning-quiet"] {
            insert_embedding(&f.pool, id, MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        }
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();
        let embedding = [1.0, 0.0, 0.0, 0.0];

        let all = find(&f.pool, &index, "sunset", Some(&embedding)).await;
        assert_eq!(sorted(all.clone()).len(), 3);
        assert_eq!(all[0], "text-and-meaning");

        assert_eq!(
            find(&f.pool, &index, "sunset, -harbor", Some(&embedding)).await,
            ["meaning-quiet"]
        );
        assert_eq!(
            sorted(find(&f.pool, &index, "sunset, -\"harbor\"", Some(&embedding)).await),
            ["meaning-harbor", "meaning-quiet"]
        );
    }

    #[tokio::test]
    async fn a_negated_word_alone_never_uses_the_semantic_index() {
        let f = fixture().await;
        insert_memory(&f.pool, "kept", Some("quiet bay"), None).await;
        insert_memory(&f.pool, "removed", Some("harbor"), None).await;
        insert_embedding(&f.pool, "kept", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();

        let outcome = run(&f.pool, &index, "-harbor", Some(&[1.0, 0.0, 0.0, 0.0])).await;
        let ids: Vec<&str> = outcome.memories.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["kept"]);
        assert!(outcome.memories[0].match_sources.is_empty());
    }

    #[tokio::test]
    async fn filters_bind_semantic_and_text_hits_of_plain_words_alike() {
        let f = fixture().await;
        insert_memory(&f.pool, "in-range", Some("sunset"), None).await;
        insert_memory(&f.pool, "out-of-range", Some("sunset"), None).await;
        insert_memory(&f.pool, "meaning-in-range", Some("dusk"), None).await;
        insert_memory(&f.pool, "meaning-out-of-range", Some("dusk"), None).await;
        insert_memory(&f.pool, "meaning-tagged", Some("dusk"), None).await;
        for id in [
            "in-range",
            "out-of-range",
            "meaning-in-range",
            "meaning-out-of-range",
            "meaning-tagged",
        ] {
            insert_embedding(&f.pool, id, MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        }
        for id in ["in-range", "meaning-in-range", "meaning-tagged"] {
            set_date(&f.pool, id, 1_650_000_000_000).await;
        }
        for id in ["out-of-range", "meaning-out-of-range"] {
            set_date(&f.pool, id, 1_550_000_000_000).await;
        }
        add_tag(&f.pool, "meaning-tagged", "skip").await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();
        let embedding = [1.0, 0.0, 0.0, 0.0];

        assert_eq!(
            sorted(find(&f.pool, &index, "@2022, sunset", Some(&embedding)).await),
            ["in-range", "meaning-in-range", "meaning-tagged"]
        );
        assert_eq!(
            sorted(find(&f.pool, &index, "@2022, -#skip, sunset", Some(&embedding)).await),
            ["in-range", "meaning-in-range"]
        );
    }

    #[tokio::test]
    async fn words_rank_by_relevance_inside_filters_and_filters_alone_list_by_date() {
        let f = fixture().await;
        insert_memory(&f.pool, "exact", Some("alar"), None).await;
        insert_memory(&f.pool, "prefix", Some("alarm alarm"), Some("alarm")).await;
        set_date(&f.pool, "exact", 100).await;
        set_date(&f.pool, "prefix", 200).await;
        add_tag(&f.pool, "exact", "work").await;
        add_tag(&f.pool, "prefix", "work").await;

        assert_eq!(find_in(&f.pool, "#work, alar").await, ["exact", "prefix"]);
        assert_eq!(find_in(&f.pool, "#work").await, ["prefix", "exact"]);
    }

    #[tokio::test]
    async fn a_quoted_phrase_still_applies_when_semantic_hits_join_the_results() {
        let f = fixture().await;
        insert_memory(&f.pool, "phrase", Some("harbor lights at dusk"), None).await;
        insert_memory(&f.pool, "similar", Some("somewhere else"), None).await;
        insert_embedding(&f.pool, "phrase", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        insert_embedding(&f.pool, "similar", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();
        let embedding = [1.0, 0.0, 0.0, 0.0];

        let ids = find(&f.pool, &index, "dusk, sunset", Some(&embedding)).await;
        assert!(ids.contains(&"similar".to_string()));

        let ids = find(
            &f.pool,
            &index,
            "\"harbor lights\", sunset",
            Some(&embedding),
        )
        .await;
        assert_eq!(ids, ["phrase"]);
    }

    #[tokio::test]
    async fn a_search_of_only_quoted_text_never_asks_the_semantic_index() {
        let f = fixture().await;
        insert_memory(&f.pool, "literal", Some("harbor"), None).await;
        insert_memory(&f.pool, "similar", Some("coast"), None).await;
        insert_embedding(&f.pool, "literal", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        insert_embedding(&f.pool, "similar", MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
        let index = VectorIndex::new();
        index.ensure_rebuilt(&f.pool).await.unwrap();

        let outcome = run(&f.pool, &index, "\"harbor\"", Some(&[1.0, 0.0, 0.0, 0.0])).await;
        let ids: Vec<&str> = outcome.memories.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["literal"]);
        assert_eq!(outcome.memories[0].match_sources, ["text"]);
    }

    #[tokio::test]
    async fn semantic_words_are_the_unquoted_positive_text_only() {
        assert_eq!(
            semantic_words(&blocks_of(
                "sailboat harbor, \"literal phrase\", -light, #tag, type:image, coast"
            )),
            "sailboat harbor coast"
        );
        assert_eq!(semantic_words(&blocks_of("\"only literal\", #tag")), "");
    }

    #[tokio::test]
    async fn each_block_reports_whether_anything_matches_it_alone() {
        let f = fixture().await;
        insert_memory(&f.pool, "m", Some("harbor"), None).await;
        add_tag(&f.pool, "m", "coast").await;
        let index = VectorIndex::new();

        let outcome = run(
            &f.pool,
            &index,
            "#coast, #nowhere, -#coast, -#nowhere, type:video, has:tasks, harbor, volcano",
            None,
        )
        .await;
        let matches: Vec<bool> = outcome.blocks.iter().map(|block| block.matches).collect();
        let indexes: Vec<usize> = outcome.blocks.iter().map(|block| block.index).collect();
        assert_eq!(indexes, [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(
            matches,
            [true, false, true, false, false, false, true, false]
        );
        assert!(outcome.memories.is_empty());
    }

    #[tokio::test]
    async fn block_status_ignores_trashed_memories_and_stays_inside_the_space() {
        let f = fixture().await;
        insert_memory(&f.pool, "trashed", Some("x"), None).await;
        insert_memory(&f.pool, "in", Some("x"), None).await;
        insert_memory(&f.pool, "out", Some("x"), None).await;
        add_tag(&f.pool, "trashed", "gone").await;
        add_tag(&f.pool, "out", "outside").await;
        add_tag(&f.pool, "in", "inside").await;
        soft_delete(&f.pool, "trashed").await;
        add_space(&f.pool, "coast", &["in"]).await;
        let index = VectorIndex::new();

        let outcome = search_memories(
            &f.pool,
            &index,
            &blocks_of("#gone, #outside, #inside"),
            None,
            None,
            Some("coast"),
        )
        .await
        .unwrap();
        let matches: Vec<bool> = outcome.blocks.iter().map(|block| block.matches).collect();
        assert_eq!(matches, [false, false, true]);
    }

    #[tokio::test]
    async fn a_trashed_memory_never_matches_a_filter() {
        let f = fixture().await;
        insert_typed(&f.pool, "gone", "image", "x").await;
        insert_typed(&f.pool, "kept", "image", "x").await;
        soft_delete(&f.pool, "gone").await;

        assert_eq!(find_in(&f.pool, "type:image").await, ["kept"]);
        assert_eq!(find_in(&f.pool, "-type:note").await, ["kept"]);
    }

    #[tokio::test]
    async fn a_filter_search_honours_its_limit_after_ordering() {
        let f = fixture().await;
        for (id, date_at) in [("old", 100), ("mid", 200), ("new", 300)] {
            insert_memory(&f.pool, id, Some("x"), None).await;
            set_date(&f.pool, id, date_at).await;
        }
        let index = VectorIndex::new();

        let outcome = search_memories(&f.pool, &index, &blocks_of("-#none"), None, Some(2), None)
            .await
            .unwrap();
        let ids: Vec<&str> = outcome.memories.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["new", "mid"]);
    }

    #[tokio::test]
    async fn no_blocks_at_all_lists_every_visible_memory_newest_first() {
        let f = fixture().await;
        for (id, date_at) in [("old", 100), ("new", 300)] {
            insert_memory(&f.pool, id, Some("x"), None).await;
            set_date(&f.pool, id, date_at).await;
        }
        insert_memory(&f.pool, "trashed", Some("x"), None).await;
        soft_delete(&f.pool, "trashed").await;
        let index = VectorIndex::new();

        let outcome = search_memories(&f.pool, &index, &[], None, None, None)
            .await
            .unwrap();
        let ids: Vec<&str> = outcome.memories.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["new", "old"]);
        assert!(outcome.blocks.is_empty());
    }
}
