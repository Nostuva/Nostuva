use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::text::{plain_text_of_body, tokenize};
use crate::aggregate::{MemoryAggregateV1, ScheduleMode, TaskState};
use crate::search::blocks::{
    block_text, Block, BlockKind, DateReading, HasName, Reading, TypeName,
};
use crate::search::date_reader::LocalDates;
use crate::search::grammar::parse_search_text_with;
use crate::tags::normalize_tag_key;

struct Document {
    memory_id: String,
    kind: String,
    mime_types: BTreeSet<String>,
    tokens: Vec<String>,
    tags: BTreeSet<String>,
    date_at: i64,
    tasks: bool,
    open_tasks: bool,
    repeat: bool,
}

#[derive(Default)]
pub struct SearchIndex {
    documents: Vec<Document>,
    postings: BTreeMap<String, Vec<usize>>,
}

const EXACT_WORD_SCORE_BONUS: f32 = 1000.0;

struct Phrase {
    tokens: Vec<String>,
    last_is_prefix: bool,
}

struct PhraseMatches {
    total: usize,
    exact: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub memory_id: String,
    pub score: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoredBlock {
    pub text: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultQuery {
    blocks: Vec<(Block, Option<Reading>)>,
    pub ignored: Vec<IgnoredBlock>,
}

impl VaultQuery {
    pub fn parse(text: &str) -> Self {
        let mut query = Self::default();
        for parsed in parse_search_text_with(text, &LocalDates).blocks {
            let shown = shown_text(&parsed.block);
            let reason = match (&parsed.error, parsed.block.kind, &parsed.reading) {
                (Some(error), _, _) => Some(error.clone()),
                (None, BlockKind::Date, None) => Some("Finish this date".to_string()),
                _ => None,
            };
            match reason {
                Some(reason) => query.ignore_once(IgnoredBlock {
                    text: shown,
                    reason,
                }),
                None => query.blocks.push((parsed.block, parsed.reading)),
            }
        }
        query
    }

    fn ignore_once(&mut self, ignored: IgnoredBlock) {
        if !self.ignored.contains(&ignored) {
            self.ignored.push(ignored);
        }
    }
}

fn shown_text(block: &Block) -> String {
    block_text(block).unwrap_or_else(|_| block.value().to_string())
}

enum Test {
    Phrases(Vec<Phrase>),
    Tag(String),
    Kind(TypeName),
    Date(DateReading),
    Has(HasName),
}

struct Condition {
    test: Test,
    negated: bool,
}

impl Condition {
    fn from_block((block, reading): &(Block, Option<Reading>)) -> Option<Self> {
        let test = match block.kind {
            BlockKind::Text => Test::Phrases(phrases_of(block)),
            BlockKind::Tag => Test::Tag(normalize_tag_key(block.value())),
            BlockKind::Type => Test::Kind(TypeName::parse(block.value())?),
            BlockKind::Date => match reading {
                Some(Reading::Date(date)) => Test::Date(*date),
                _ => return None,
            },
            BlockKind::Has => Test::Has(HasName::parse(block.value())?),
        };
        Some(Self {
            test,
            negated: block.negated,
        })
    }
}

fn phrases_of(block: &Block) -> Vec<Phrase> {
    let texts: Vec<&str> = if block.exact {
        vec![block.value()]
    } else {
        block.value().split_whitespace().collect()
    };
    texts
        .into_iter()
        .map(|text| Phrase {
            tokens: tokenize(text),
            last_is_prefix: !block.exact,
        })
        .collect()
}

pub(crate) fn matchable_fingerprint(aggregate: &MemoryAggregateV1) -> String {
    let fields = (
        &aggregate.memory.kind,
        aggregate
            .files
            .iter()
            .filter(|file| file.mime_type == "application/pdf")
            .map(|file| &file.mime_type)
            .collect::<BTreeSet<_>>(),
        tokens_with_field_boundaries(searchable_parts(aggregate, false)),
        aggregate.memory.date_at,
        aggregate
            .tags
            .iter()
            .map(|tag| &tag.tag_key)
            .collect::<BTreeSet<_>>(),
        aggregate
            .task_items
            .iter()
            .any(|task| task.deleted_at.is_none()),
        aggregate.task_items.iter().any(|task| {
            task.deleted_at.is_none() && task.state == crate::aggregate::TaskState::Pending
        }),
        aggregate.schedules.iter().any(|schedule| {
            schedule.enabled && schedule.mode == crate::aggregate::ScheduleMode::Recurring
        }),
        aggregate
            .signals
            .iter()
            .flat_map(|signal| &signal.colors)
            .map(|color| (color.lab_l, color.lab_a, color.lab_b))
            .collect::<BTreeSet<_>>(),
    );
    hex::encode(Sha256::digest(
        serde_json::to_vec(&fields).expect("searchable fields serialize"),
    ))
}

impl SearchIndex {
    pub fn build<'a>(aggregates: impl Iterator<Item = &'a MemoryAggregateV1>) -> Self {
        let mut index = Self::default();
        for aggregate in aggregates {
            index.add(aggregate);
        }
        index
    }

    fn add(&mut self, aggregate: &MemoryAggregateV1) {
        let position = self.documents.len();
        let tokens = tokens_with_field_boundaries(searchable_parts(aggregate, true));
        for token in tokens
            .iter()
            .filter(|t| *t != FIELD_BOUNDARY)
            .collect::<BTreeSet<_>>()
        {
            self.postings
                .entry(token.clone())
                .or_default()
                .push(position);
        }
        self.documents.push(Document {
            memory_id: aggregate.memory.id.clone(),
            kind: aggregate.memory.kind.clone(),
            mime_types: aggregate
                .files
                .iter()
                .map(|file| file.mime_type.clone())
                .collect(),
            tokens,
            tags: tag_keys(aggregate),
            date_at: aggregate.memory.date_at,
            tasks: aggregate
                .task_items
                .iter()
                .any(|task| task.deleted_at.is_none()),
            open_tasks: aggregate
                .task_items
                .iter()
                .any(|task| task.deleted_at.is_none() && task.state == TaskState::Pending),
            repeat: aggregate
                .schedules
                .iter()
                .any(|schedule| schedule.enabled && schedule.mode == ScheduleMode::Recurring),
        });
    }

    pub fn search(&self, query: &VaultQuery) -> Vec<Hit> {
        let conditions: Vec<Condition> = query
            .blocks
            .iter()
            .filter_map(Condition::from_block)
            .collect();
        if conditions.is_empty() {
            return Vec::new();
        }
        let (excluding, requiring): (Vec<&Condition>, Vec<&Condition>) =
            conditions.iter().partition(|condition| condition.negated);
        let required_words: Vec<&Phrase> = requiring
            .iter()
            .filter_map(|condition| match &condition.test {
                Test::Phrases(phrases) => Some(phrases),
                _ => None,
            })
            .flatten()
            .collect();
        let required_phrases: Vec<&Phrase> = required_words
            .iter()
            .copied()
            .filter(|phrase| !phrase.tokens.is_empty())
            .collect();
        let only_wordless_text = !required_words.is_empty()
            && required_phrases.is_empty()
            && requiring
                .iter()
                .all(|condition| matches!(condition.test, Test::Phrases(_)));
        if only_wordless_text {
            return Vec::new();
        }
        self.candidates(&required_phrases)
            .into_iter()
            .map(|position| &self.documents[position])
            .filter(|document| {
                requiring
                    .iter()
                    .all(|condition| holds_outside_text(document, &condition.test))
            })
            .filter(|document| {
                !excluding
                    .iter()
                    .any(|condition| excludes(document, condition))
            })
            .filter_map(|document| {
                let matches = required_phrases
                    .iter()
                    .map(|phrase| count_phrase(&document.tokens, phrase))
                    .collect::<Vec<_>>();
                matches.iter().all(|found| found.total > 0).then(|| Hit {
                    memory_id: document.memory_id.clone(),
                    score: 1.0
                        + matches.iter().map(|found| found.total).sum::<usize>() as f32
                        + EXACT_WORD_SCORE_BONUS
                            * matches.iter().filter(|found| found.exact > 0).count() as f32,
                })
            })
            .collect()
    }

    fn candidates(&self, phrases: &[&Phrase]) -> Vec<usize> {
        let mut lists = phrases.iter().flat_map(|phrase| {
            let last = phrase.tokens.len() - 1;
            phrase.tokens.iter().enumerate().map(move |(at, token)| {
                self.postings_of(token, phrase.last_is_prefix && at == last)
            })
        });
        let Some(first) = lists.next() else {
            return (0..self.documents.len()).collect();
        };
        let mut candidates = first;
        for list in lists {
            candidates.retain(|position| list.binary_search(position).is_ok());
        }
        candidates
    }

    fn postings_of(&self, token: &str, as_prefix: bool) -> Vec<usize> {
        if !as_prefix {
            return self.postings.get(token).cloned().unwrap_or_default();
        }
        let mut positions: Vec<usize> = self
            .postings
            .range::<str, _>((Bound::Included(token), Bound::Unbounded))
            .take_while(|(word, _)| word.starts_with(token))
            .flat_map(|(_, positions)| positions.iter().copied())
            .collect();
        positions.sort_unstable();
        positions.dedup();
        positions
    }
}

fn count_phrase(tokens: &[String], phrase: &Phrase) -> PhraseMatches {
    let (last, leading) = phrase
        .tokens
        .split_last()
        .expect("a phrase has at least one token");
    let mut found = PhraseMatches { total: 0, exact: 0 };
    for window in tokens.windows(phrase.tokens.len()) {
        let (window_last, window_leading) = window.split_last().expect("window is not empty");
        if window_leading != leading {
            continue;
        }
        if window_last == last {
            found.total += 1;
            found.exact += 1;
        } else if phrase.last_is_prefix && window_last.starts_with(last.as_str()) {
            found.total += 1;
        }
    }
    found
}

fn holds_outside_text(document: &Document, test: &Test) -> bool {
    match test {
        Test::Phrases(_) => true,
        Test::Tag(key) => document.tags.contains(key),
        Test::Kind(name) => has_kind(document, *name),
        Test::Date(date) => (date.from_ms..date.to_ms).contains(&document.date_at),
        Test::Has(HasName::Tasks) => document.tasks,
        Test::Has(HasName::OpenTasks) => document.open_tasks,
        Test::Has(HasName::Repeat) => document.repeat,
    }
}

fn has_kind(document: &Document, name: TypeName) -> bool {
    name.memory_types().contains(&document.kind.as_str())
        || name
            .attachment_mime()
            .is_some_and(|mime| document.mime_types.contains(mime))
}

fn excludes(document: &Document, condition: &Condition) -> bool {
    match &condition.test {
        Test::Phrases(phrases) => {
            let found_all = phrases.iter().all(|phrase| {
                !phrase.tokens.is_empty() && count_phrase(&document.tokens, phrase).total > 0
            });
            !phrases.is_empty() && found_all
        }
        test => holds_outside_text(document, test),
    }
}

fn tag_keys(aggregate: &MemoryAggregateV1) -> BTreeSet<String> {
    aggregate
        .tags
        .iter()
        .map(|tag| normalize_tag_key(tag.tag_name.as_deref().unwrap_or(&tag.tag_key)))
        .collect()
}

const FIELD_BOUNDARY: &str = "\u{0}";

fn tokens_with_field_boundaries(parts: Vec<String>) -> Vec<String> {
    let mut tokens = Vec::new();
    for part in parts {
        tokens.extend(tokenize(&part));
        tokens.push(FIELD_BOUNDARY.to_string());
    }
    tokens
}

fn searchable_parts(aggregate: &MemoryAggregateV1, schedules: bool) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let memory = &aggregate.memory;
    parts.extend(memory.title.clone());
    parts.extend(memory.body.as_deref().map(plain_text_of_body));
    parts.extend(memory.description.clone());
    parts.extend(memory.source_url.clone());
    if memory.kind == "link" {
        if let Some(payload) = memory
            .payload_json
            .as_deref()
            .and_then(|json| serde_json::from_str::<Value>(json).ok())
        {
            for field in ["title", "description", "readableText"] {
                parts.extend(
                    payload
                        .get(field)
                        .and_then(Value::as_str)
                        .map(str::to_string),
                );
            }
        }
    }
    parts.extend(
        aggregate
            .files
            .iter()
            .filter(|file| {
                schedules
                    || !aggregate
                        .pdf_annotations
                        .iter()
                        .any(|layer| layer.layer_content_hash == file.content_hash)
            })
            .filter_map(|f| f.original_name.clone()),
    );
    parts.extend(aggregate.voice.iter().filter_map(|v| v.transcript.clone()));
    parts.extend(aggregate.signals.iter().filter_map(derived_text));
    for task in &aggregate.task_items {
        parts.extend(task.text.clone());
        parts.extend(task.comment.clone());
    }
    parts.extend(
        aggregate
            .counter_entries
            .iter()
            .filter_map(|e| e.note.clone()),
    );
    for schedule in aggregate.schedules.iter().filter(|_| schedules) {
        parts.extend(schedule.custom_title.clone());
        parts.extend(schedule.custom_body.clone());
    }
    parts.extend(
        aggregate
            .outgoing_links
            .iter()
            .filter_map(|l| l.label.clone()),
    );
    parts
}

fn derived_text(signal: &crate::aggregate::SignalRecord) -> Option<String> {
    if !matches!(signal.signal_type.as_str(), "ocr" | "caption") {
        return None;
    }
    let data: Value = serde_json::from_str(&signal.data_json).ok()?;
    data.get("text")?.as_str().map(str::to_string)
}
