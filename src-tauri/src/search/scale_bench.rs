//! Search at library scale. Ignored by default; run in release:
//!
//! ```sh
//! cargo test --release --lib search::scale_bench -- --ignored --nocapture
//! ```
//!
//! `NOSTUVA_BENCH_MEMORIES` sets the library size (default 10000),
//! `NOSTUVA_BENCH_RUNS` the timed runs per case (default 30), and
//! `NOSTUVA_MEASURE_MODELS=<models dir>` adds query-embedding latency with and
//! without concurrent background embedding.

use crate::media::embeddings::{EMBEDDING_DIM, EMBEDDING_MODEL_KEY, MODEL_VERSION};
use crate::search::blocks::Block;
use crate::search::date_reader::LocalDates;
use crate::search::grammar::parse_search_text_with;
use crate::search::memory_search::{search_memories, SemanticQuery};
use crate::vectors::VectorIndex;
use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::time::{Duration, Instant};

const SPACES: [(&str, usize); 3] = [("small", 200), ("medium", 2000), ("large", 5000)];
const CLUSTERS: usize = 200;
const TAGS: usize = 300;
const DAY_MS: i64 = 86_400_000;
const START_MS: i64 = 1_609_459_200_000;
const PLANTED: [(&str, f64); 4] = [
    ("sunset", 0.01),
    ("invoice", 0.005),
    ("harbour", 0.02),
    ("alarm", 0.002),
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, low: usize, high: usize) -> usize {
        low + self.below(high - low + 1)
    }

    fn gaussian(&mut self) -> f32 {
        let (u, v) = (self.unit().max(1e-12), self.unit());
        ((-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()) as f32
    }

    fn zipf(&mut self, n: usize) -> usize {
        let x = self.unit();
        (((n as f64 + 1.0).powf(x) - 1.0) as usize).min(n - 1)
    }
}

struct Vocabulary {
    words: Vec<String>,
}

impl Vocabulary {
    fn new(rng: &mut Rng, size: usize) -> Self {
        const ONSETS: [&str; 24] = [
            "s", "t", "c", "p", "b", "m", "d", "r", "f", "h", "l", "w", "g", "n", "st", "tr", "pr",
            "ch", "sh", "br", "k", "v", "", "",
        ];
        const VOWELS: [&str; 9] = ["a", "e", "i", "o", "u", "ea", "ou", "ai", "io"];
        const CODAS: [&str; 12] = ["", "", "n", "r", "s", "t", "l", "m", "nd", "st", "ng", "ck"];
        let mut words = Vec::with_capacity(size);
        let mut seen = std::collections::HashSet::new();
        while words.len() < size {
            let syllables = 1 + rng.zipf(4);
            let mut word = String::new();
            for _ in 0..syllables {
                word.push_str(ONSETS[rng.below(ONSETS.len())]);
                word.push_str(VOWELS[rng.below(VOWELS.len())]);
                word.push_str(CODAS[rng.below(CODAS.len())]);
            }
            if word.len() >= 2 && seen.insert(word.clone()) {
                words.push(word);
            }
        }
        Self { words }
    }

    fn sentence(&self, rng: &mut Rng, count: usize) -> String {
        let mut out = String::with_capacity(count * 7);
        for index in 0..count {
            if index > 0 {
                out.push(' ');
            }
            out.push_str(&self.words[rng.zipf(self.words.len())]);
        }
        out
    }

    fn text(&self, rng: &mut Rng, count: usize) -> String {
        let mut text = self.sentence(rng, count);
        for (word, share) in PLANTED {
            if rng.unit() < share {
                text.push(' ');
                text.push_str(word);
            }
        }
        text
    }
}

fn note_body(vocabulary: &Vocabulary, rng: &mut Rng, words: usize) -> String {
    let mut paragraphs = Vec::new();
    let mut left = words;
    while left > 0 {
        let take = left.min(rng.range(30, 90));
        left -= take;
        paragraphs.push(json!({
            "type": "paragraph",
            "content": [{ "type": "text", "text": vocabulary.text(rng, take) }]
        }));
    }
    json!({ "type": "doc", "content": paragraphs }).to_string()
}

fn unit_vector(values: Vec<f32>) -> Vec<f32> {
    let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    values.into_iter().map(|v| v / norm).collect()
}

fn near(center: &[f32], rng: &mut Rng, spread: f32) -> Vec<f32> {
    unit_vector(
        center
            .iter()
            .map(|value| value + spread * rng.gaussian() / (EMBEDDING_DIM as f32).sqrt())
            .collect(),
    )
}

pub(crate) async fn bench_pool(path: &std::path::Path) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .expect("open bench database");
    sqlx::query("PRAGMA journal_mode=WAL")
        .execute(&pool)
        .await
        .unwrap();
    pool
}

struct Library {
    centers: Vec<Vec<f32>>,
    long_notes: Vec<String>,
    short_notes: Vec<String>,
    images: Vec<String>,
    long_texts: Vec<String>,
    rare_tag: String,
}

async fn generate(pool: &SqlitePool, count: usize) -> Library {
    let mut rng = Rng(0x5EED_0960);
    let vocabulary = Vocabulary::new(&mut rng, 30_000);
    let centers: Vec<Vec<f32>> = (0..CLUSTERS)
        .map(|_| unit_vector((0..EMBEDDING_DIM).map(|_| rng.gaussian()).collect()))
        .collect();
    let tags: Vec<String> = (0..TAGS)
        .map(|index| match index {
            0 => "travel".to_string(),
            1 => "work".to_string(),
            _ => format!("{}{}", vocabulary.words[index * 7], index),
        })
        .collect();
    let mut library = Library {
        centers: centers.clone(),
        long_notes: Vec::new(),
        short_notes: Vec::new(),
        images: Vec::new(),
        long_texts: Vec::new(),
        rare_tag: tags[150].clone(),
    };

    sqlx::raw_sql(
        "INSERT INTO spaces (id, name, slug) VALUES ('small','small','small'),('medium','medium','medium'),('large','large','large')",
    )
    .execute(pool)
    .await
    .unwrap();

    let mut tx = pool.begin().await.unwrap();
    for index in 0..count {
        let id = format!("{:032x}", rng.next() as u128 | ((index as u128) << 64));
        let date_at =
            START_MS + rng.below(5 * 365) as i64 * DAY_MS + rng.below(DAY_MS as usize) as i64;
        let roll = rng.unit();
        let (kind, title, body, payload, mime): (
            &str,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<&str>,
        ) = if roll < 0.45 {
            let length = match rng.unit() {
                x if x < 0.70 => rng.range(20, 150),
                x if x < 0.95 => rng.range(150, 800),
                _ => rng.range(2000, 6000),
            };
            let body = note_body(&vocabulary, &mut rng, length);
            if length >= 2000 {
                library.long_notes.push(id.clone());
            } else if length < 150 {
                library.short_notes.push(id.clone());
            }
            let words = rng.range(2, 6);
            let title = Some(vocabulary.text(&mut rng, words));
            ("note", title, Some(body), None, None)
        } else if roll < 0.70 {
            library.images.push(id.clone());
            let title = (rng.unit() < 0.3).then(|| vocabulary.text(&mut rng, 3));
            ("image", title, None, None, Some("image/jpeg"))
        } else if roll < 0.75 {
            ("video", None, None, None, Some("video/mp4"))
        } else if roll < 0.85 {
            let words = rng.range(300, 3000);
            let readable = vocabulary.text(&mut rng, words);
            if library.long_texts.len() < 50 {
                library.long_texts.push(readable.clone());
            }
            let payload = json!({
                "title": vocabulary.text(&mut rng, 6),
                "description": vocabulary.text(&mut rng, 25),
                "readableText": readable,
            })
            .to_string();
            (
                "link",
                Some(vocabulary.text(&mut rng, 5)),
                None,
                Some(payload),
                None,
            )
        } else if roll < 0.90 {
            (
                "file",
                Some(vocabulary.text(&mut rng, 3)),
                None,
                None,
                Some("application/pdf"),
            )
        } else if roll < 0.95 {
            (
                "voice",
                Some(vocabulary.text(&mut rng, 3)),
                None,
                None,
                Some("audio/ogg"),
            )
        } else {
            let words = rng.range(5, 40);
            let body = note_body(&vocabulary, &mut rng, words);
            ("note", None, Some(body), None, None)
        };
        let deleted_at = (rng.unit() < 0.02).then_some(date_at + DAY_MS);
        sqlx::query(
            "INSERT INTO memories (id, type, title, body, payload_json, source_url, created_at, updated_at, date_at, deleted_at, is_pinned)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(kind)
        .bind(&title)
        .bind(&body)
        .bind(&payload)
        .bind((kind == "link").then(|| format!("https://example.com/{index}")))
        .bind(date_at)
        .bind(date_at)
        .bind(date_at)
        .bind(deleted_at)
        .bind((rng.unit() < 0.01) as i64)
        .execute(&mut *tx)
        .await
        .unwrap();

        if let Some(mime) = mime {
            let attachment = format!("{:032x}", rng.next() as u128 | 1 << 100);
            sqlx::query(
                "INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height, original_name, storage_relpath, created_at)
                 VALUES (?, ?, ?, ?, 4032, 3024, ?, ?, ?)",
            )
            .bind(&attachment)
            .bind(format!("{attachment}{attachment}"))
            .bind(mime)
            .bind(rng.range(50_000, 8_000_000) as i64)
            .bind(format!("IMG_{index}.jpg"))
            .bind(format!("ab/{attachment}"))
            .bind(date_at)
            .execute(&mut *tx)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO memory_attachments (memory_id, attachment_id, position) VALUES (?, ?, 0)",
            )
            .bind(&id)
            .bind(&attachment)
            .execute(&mut *tx)
            .await
            .unwrap();
        }

        if kind == "image" && rng.unit() < 0.4 {
            let words = rng.range(5, 300);
            let text = vocabulary.text(&mut rng, words);
            sqlx::query(
                "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json) VALUES (?, 'ocr', 'ppocr', ?)",
            )
            .bind(&id)
            .bind(json!({ "text": text }).to_string())
            .execute(&mut *tx)
            .await
            .unwrap();
        }

        let cluster = rng.zipf(CLUSTERS);
        let modalities: &[&str] = match kind {
            "image" | "video" => &["image"],
            "note" | "link" => &["text"],
            _ if rng.unit() < 0.5 => &["text"],
            _ => &[],
        };
        for modality in modalities {
            let vector = near(&centers[cluster], &mut rng, 0.9);
            sqlx::query(
                "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json, version, model_id, dimension)
                 VALUES (?, 'embedding', ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(EMBEDDING_MODEL_KEY)
            .bind(json!({ "embedding": vector, "modality": modality }).to_string())
            .bind(MODEL_VERSION)
            .bind(EMBEDDING_MODEL_KEY)
            .bind(EMBEDDING_DIM as i64)
            .execute(&mut *tx)
            .await
            .unwrap();
        }

        let user_tags = match rng.unit() {
            x if x < 0.5 => 0,
            x if x < 0.8 => 1,
            _ => rng.range(2, 4),
        };
        let mut chosen = std::collections::BTreeSet::new();
        for _ in 0..user_tags {
            chosen.insert((rng.zipf(TAGS), "user"));
        }
        if kind == "image" {
            for _ in 0..rng.range(2, 5) {
                chosen.insert((10 + rng.zipf(TAGS - 10), "auto"));
            }
        }
        let mut keys = std::collections::HashSet::new();
        for (tag, added_by) in chosen {
            if !keys.insert(tag) {
                continue;
            }
            sqlx::query(
                "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by) VALUES (?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(&tags[tag])
            .bind(crate::tags::tag_key(&tags[tag]))
            .bind(added_by)
            .execute(&mut *tx)
            .await
            .unwrap();
        }

        for (space, members) in SPACES {
            if rng.unit() < members as f64 / count as f64 {
                sqlx::query("INSERT INTO space_memories (space_id, memory_id) VALUES (?, ?)")
                    .bind(space)
                    .bind(&id)
                    .execute(&mut *tx)
                    .await
                    .unwrap();
            }
        }
    }
    tx.commit().await.unwrap();
    sqlx::query("ANALYZE").execute(pool).await.unwrap();
    library
}

fn blocks(text: &str) -> Vec<Block> {
    parse_search_text_with(text, &LocalDates)
        .blocks
        .into_iter()
        .map(|parsed| parsed.block)
        .collect()
}

struct Stats {
    p50: f64,
    p95: f64,
    max: f64,
}

fn stats(mut samples: Vec<f64>) -> Stats {
    samples.sort_by(f64::total_cmp);
    let at = |q: f64| samples[((samples.len() as f64 - 1.0) * q).round() as usize];
    Stats {
        p50: at(0.5),
        p95: at(0.95),
        max: *samples.last().unwrap(),
    }
}

fn runs() -> usize {
    std::env::var("NOSTUVA_BENCH_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(30)
}

fn report(case: &str, samples: Vec<f64>, extra: serde_json::Value) {
    let s = stats(samples);
    println!(
        "{}",
        json!({ "case": case, "p50_ms": round(s.p50), "p95_ms": round(s.p95), "max_ms": round(s.max), "extra": extra })
    );
}

fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

async fn time_search(
    pool: &SqlitePool,
    index: &VectorIndex,
    case: &str,
    text: &str,
    space: Option<&str>,
    embedding: Option<&[f32]>,
) {
    let blocks = blocks(text);
    let mut samples = Vec::new();
    let mut found = 0;
    let mut bytes = 0;
    for run in 0..runs() + 3 {
        let start = Instant::now();
        let semantic = embedding.map(|embedding| SemanticQuery {
            model_key: EMBEDDING_MODEL_KEY,
            embedding,
        });
        let outcome = search_memories(pool, index, &blocks, semantic, None, space)
            .await
            .unwrap();
        let encoded = serde_json::to_vec(&outcome).unwrap();
        if run >= 3 {
            samples.push(ms(start));
        }
        found = outcome.ids.len();
        bytes = encoded.len();
    }
    report(
        case,
        samples,
        json!({ "query": text, "space": space, "results": found, "json_kib": bytes / 1024 }),
    );
}

/// The FTS part of a word query alone: match, rank, first 200.
async fn time_fts_alone(pool: &SqlitePool, case: &str, prefix: &str) {
    let expression = format!("\"{prefix}\"*");
    let mut samples = Vec::new();
    let mut found = 0;
    for run in 0..runs() + 3 {
        let start = Instant::now();
        let rows = sqlx::query(
            "SELECT rowid FROM memories_fts WHERE memories_fts MATCH ? ORDER BY rank LIMIT 200",
        )
        .bind(&expression)
        .fetch_all(pool)
        .await
        .unwrap();
        if run >= 3 {
            samples.push(ms(start));
        }
        found = rows.len();
    }
    report(case, samples, json!({ "query": prefix, "results": found }));
}

async fn time_statement(pool: &SqlitePool, case: &str, statements: Vec<(String, Vec<String>)>) {
    let mut samples = Vec::new();
    for (sql, binds) in statements {
        let start = Instant::now();
        let mut query = sqlx::query(&sql);
        for bind in &binds {
            query = query.bind(bind);
        }
        query.execute(pool).await.unwrap();
        samples.push(ms(start));
    }
    report(case, samples, json!({}));
}

async fn explain(pool: &SqlitePool, label: &str, sql: &str) {
    let rows = sqlx::query(&format!("EXPLAIN QUERY PLAN {sql}"))
        .fetch_all(pool)
        .await
        .unwrap();
    let plan: Vec<String> = rows
        .iter()
        .map(|row| row.get::<String, _>("detail"))
        .collect();
    println!("{}", json!({ "plan": label, "detail": plan }));
}

const DASHBOARD_SQL: &str = "SELECT m.*, COALESCE(json_group_array(CASE WHEN a.id IS NOT NULL THEN json_object('id', a.id, 'mime_type', a.mime_type, 'held_by', json((SELECT json_group_array(h.vault_space_id) FROM held_attachments h WHERE h.attachment_id = a.id))) END) FILTER (WHERE a.id IS NOT NULL), '[]') as attachments_json
  FROM memories m
  LEFT JOIN memory_attachments ma ON ma.memory_id = m.id
  LEFT JOIN attachments a ON a.id = ma.attachment_id
  WHERE m.deleted_at IS NULL
  GROUP BY m.id
  ORDER BY m.date_at DESC, m.id DESC";

fn rss_mib() -> f64 {
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok();
    output
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.trim().parse::<f64>().ok())
        .map(|kib| kib / 1024.0)
        .unwrap_or(0.0)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "benchmark: cargo test --release --lib search::scale_bench -- --ignored --nocapture"]
async fn search_at_library_scale() {
    let count: usize = std::env::var("NOSTUVA_BENCH_MEMORIES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10_000);
    let dir = tempfile::tempdir().unwrap();
    let pool = bench_pool(&dir.path().join("memories.db")).await;
    crate::testing::apply_migrations(&pool).await;

    let start = Instant::now();
    let library = generate(&pool, count).await;
    let db_bytes = std::fs::metadata(dir.path().join("memories.db"))
        .map(|m| m.len())
        .unwrap_or(0);
    let fts_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM memories_fts")
        .fetch_one(&pool)
        .await
        .unwrap();
    println!(
        "{}",
        json!({ "event": "generated", "memories": count, "seconds": round(start.elapsed().as_secs_f64()), "db_mib": db_bytes / 1_048_576, "fts_rows": fts_rows })
    );

    let index = VectorIndex::new();
    let rss_before = rss_mib();
    let start = Instant::now();
    index.ensure_rebuilt(&pool).await.unwrap();
    println!(
        "{}",
        json!({ "event": "vector_index_rebuilt", "ms": round(ms(start)), "vectors": index.len(EMBEDDING_MODEL_KEY), "rss_delta_mib": round(rss_mib() - rss_before) })
    );

    let mut rng = Rng(42);
    let query_vector = near(&library.centers[3], &mut rng, 0.6);
    let semantic = Some(query_vector.as_slice());

    for word in ["sunset", "invoice"] {
        for length in 1..=6 {
            let prefix = &word[..length.min(word.len())];
            time_fts_alone(&pool, &format!("fts_match_rank_{length}"), prefix).await;
            time_search(
                &pool,
                &index,
                &format!("word_{length}_fts_only"),
                prefix,
                None,
                None,
            )
            .await;
            time_search(
                &pool,
                &index,
                &format!("word_{length}_semantic"),
                prefix,
                None,
                semantic,
            )
            .await;
        }
    }
    time_search(&pool, &index, "multi_word", "sunset harb", None, semantic).await;
    time_search(
        &pool,
        &index,
        "multi_word_three",
        "harbour sunset invo",
        None,
        semantic,
    )
    .await;
    time_search(&pool, &index, "quoted", "\"harbour\"", None, None).await;
    time_search(&pool, &index, "negated", "harbour -sunset", None, semantic).await;

    time_search(&pool, &index, "filter_tag_common", "#travel", None, None).await;
    time_search(
        &pool,
        &index,
        "filter_tag_rare",
        &format!("#{}", library.rare_tag),
        None,
        None,
    )
    .await;
    time_search(&pool, &index, "filter_type_image", "type:image", None, None).await;
    time_search(&pool, &index, "filter_type_video", "type:video", None, None).await;
    time_search(&pool, &index, "filter_type_note", "type:note", None, None).await;
    time_search(&pool, &index, "filter_type_pdf", "type:pdf", None, None).await;
    time_search(
        &pool,
        &index,
        "filter_tag_and_type",
        "#travel type:image",
        None,
        None,
    )
    .await;
    time_search(
        &pool,
        &index,
        "filter_negated_type",
        "-type:image",
        None,
        None,
    )
    .await;
    time_search(&pool, &index, "filter_year", "@2023", None, None).await;
    time_search(
        &pool,
        &index,
        "filter_and_word",
        "type:image harbour",
        None,
        semantic,
    )
    .await;

    for (space, _) in SPACES {
        time_search(
            &pool,
            &index,
            &format!("space_{space}_word"),
            "harbour",
            Some(space),
            semantic,
        )
        .await;
        time_search(
            &pool,
            &index,
            &format!("space_{space}_prefix_1"),
            "s",
            Some(space),
            semantic,
        )
        .await;
        time_search(
            &pool,
            &index,
            &format!("space_{space}_filter"),
            "type:image",
            Some(space),
            None,
        )
        .await;
    }

    let mut samples = Vec::new();
    for _ in 0..runs() {
        let start = Instant::now();
        let hits = index
            .search_relevant(EMBEDDING_MODEL_KEY, &query_vector, 200)
            .unwrap();
        samples.push(ms(start));
        assert!(hits.len() <= 200);
    }
    report("vector_search_global_200", samples, json!({}));
    let mut samples = Vec::new();
    for _ in 0..runs().min(10) {
        let start = Instant::now();
        index
            .search_relevant(
                EMBEDDING_MODEL_KEY,
                &query_vector,
                index.len(EMBEDDING_MODEL_KEY),
            )
            .unwrap();
        samples.push(ms(start));
    }
    report("vector_search_exhaustive", samples, json!({}));

    let pick = |ids: &Vec<String>, n: usize| -> Vec<String> {
        ids.iter().cycle().take(n).cloned().collect()
    };
    let runs = runs();
    time_statement(
        &pool,
        "update_short_note_title",
        pick(&library.short_notes, runs)
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                (
                    "UPDATE memories SET title = ?, updated_at = updated_at + 1 WHERE id = ?"
                        .to_string(),
                    vec![format!("renamed sunset {i}"), id],
                )
            })
            .collect(),
    )
    .await;
    time_statement(
        &pool,
        "update_long_note_title",
        pick(&library.long_notes, runs)
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                (
                    "UPDATE memories SET title = ?, updated_at = updated_at + 1 WHERE id = ?"
                        .to_string(),
                    vec![format!("renamed harbour {i}"), id],
                )
            })
            .collect(),
    )
    .await;
    time_statement(
        &pool,
        "toggle_pin",
        pick(&library.short_notes, runs)
            .into_iter()
            .map(|id| {
                (
                    "UPDATE memories SET is_pinned = 1 - is_pinned WHERE id = ?".to_string(),
                    vec![id],
                )
            })
            .collect(),
    )
    .await;
    time_statement(
        &pool,
        "trash_and_restore",
        pick(&library.short_notes, runs)
            .into_iter()
            .map(|id| (
                "UPDATE memories SET deleted_at = CASE WHEN deleted_at IS NULL THEN 1 ELSE NULL END WHERE id = ?".to_string(),
                vec![id],
            ))
            .collect(),
    )
    .await;
    time_statement(
        &pool,
        "insert_ocr_signal",
        pick(&library.images, runs)
            .into_iter()
            .map(|id| (
                "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json) VALUES (?, 'ocr', 'bench', ?)".to_string(),
                vec![id, json!({ "text": "receipt total harbour sunset" }).to_string()],
            ))
            .collect(),
    )
    .await;
    time_statement(
        &pool,
        "delete_ocr_signal",
        pick(&library.images, runs)
            .into_iter()
            .map(|id| {
                (
                    "DELETE FROM memory_signals WHERE memory_id = ? AND producer = 'bench'"
                        .to_string(),
                    vec![id],
                )
            })
            .collect(),
    )
    .await;
    time_statement(
        &pool,
        "insert_memory_note",
        (0..runs)
            .map(|i| {
                (
                    "INSERT INTO memories (type, title, body) VALUES ('note', ?, ?)".to_string(),
                    vec![
                        format!("fresh {i}"),
                        format!("a new note about the harbour {i}"),
                    ],
                )
            })
            .collect(),
    )
    .await;

    explain(&pool, "dashboard", DASHBOARD_SQL).await;
    explain(
        &pool,
        "filter_tag",
        "SELECT m.id FROM memories m WHERE m.deleted_at IS NULL AND EXISTS (SELECT 1 FROM memory_tags mt WHERE mt.memory_id = m.id AND mt.tag_key = 'travel') ORDER BY m.date_at DESC, m.id DESC",
    )
    .await;
    explain(
        &pool,
        "filter_type",
        "SELECT m.id FROM memories m WHERE m.deleted_at IS NULL AND m.type IN ('image') ORDER BY m.date_at DESC, m.id DESC",
    )
    .await;
    explain(
        &pool,
        "derived_text_for_one",
        "SELECT group_concat(d.text, ' ') FROM memory_derived_text d WHERE d.memory_id = 'x'",
    )
    .await;

    if let Ok(models) = std::env::var("NOSTUVA_MEASURE_MODELS") {
        query_embedding_latency(
            std::path::PathBuf::from(models).join("embeddinggemma2"),
            &library,
            &pool,
            &index,
        )
        .await;
    }
    pool.close().await;
}

async fn query_embedding_latency(
    directory: std::path::PathBuf,
    library: &Library,
    pool: &SqlitePool,
    index: &VectorIndex,
) {
    use crate::media::document_tokens::{DocumentInput, TextPriority};
    use crate::media::embeddings::{EmbeddingGemmaEncoder, TextRole};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    let rss_start = rss_mib();
    let encoder = EmbeddingGemmaEncoder::new(directory.clone());
    let start = Instant::now();
    encode_query(&encoder, "warm up").await;
    println!(
        "{}",
        json!({ "event": "query_model_loaded", "ms": round(ms(start)), "rss_delta_mib": round(rss_mib() - rss_start) })
    );
    let queries: Vec<String> = (0..runs())
        .map(|i| {
            format!(
                "{} {}",
                [
                    "sunset over the harbour",
                    "invoice from march",
                    "my cat sleeping",
                    "train tickets"
                ][i % 4],
                i
            )
        })
        .collect();

    let mut samples = Vec::new();
    for query in &queries {
        let start = Instant::now();
        encode_query(&encoder, &format!("idle {query}")).await;
        samples.push(ms(start));
    }
    report("query_embedding_idle", samples, json!({}));

    let mut samples = Vec::new();
    let mut rng = Rng(7);
    for query in &queries {
        tokio::time::sleep(Duration::from_millis(50 + rng.below(250) as u64)).await;
        let start = Instant::now();
        encode_query(&encoder, &format!("spaced {query}")).await;
        samples.push(ms(start));
    }
    report(
        "query_embedding_idle_spaced_like_typing",
        samples,
        json!({}),
    );
    typed_searches(pool, index, &encoder, "typed_search_end_to_end_idle").await;

    let stop = Arc::new(AtomicBool::new(false));
    let background_jobs = Arc::new(AtomicUsize::new(0));
    let long_text = library
        .long_texts
        .iter()
        .max_by_key(|text| text.len())
        .cloned()
        .unwrap_or_default();
    let mut workers = Vec::new();
    for lane in 0..2 {
        let stop = stop.clone();
        let jobs = background_jobs.clone();
        let directory = directory.clone();
        let long_text = long_text.clone();
        workers.push(tokio::spawn(async move {
            let encoder = EmbeddingGemmaEncoder::new(directory);
            let mut turn = lane;
            while !stop.load(Ordering::Relaxed) {
                match turn % 3 {
                    0 => {
                        encoder
                            .encode_documents(vec![DocumentInput::whole(
                                long_text.clone(),
                                TextPriority::User,
                            )])
                            .await
                            .unwrap();
                    }
                    1 => {
                        encoder
                            .encode_text(&long_text, TextRole::Document)
                            .await
                            .unwrap();
                    }
                    _ => {
                        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(
                            768,
                            768,
                            |x, y| {
                                image::Rgb([
                                    (x % 251) as u8,
                                    (y % 241) as u8,
                                    ((x * y) % 239) as u8,
                                ])
                            },
                        ));
                        if encoder.image_files_present() {
                            encoder.encode_pixels(image).await.unwrap();
                        }
                    }
                }
                jobs.fetch_add(1, Ordering::Relaxed);
                turn += 1;
            }
        }));
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let mut samples = Vec::new();
    let mut rng = Rng(7);
    for query in &queries {
        tokio::time::sleep(Duration::from_millis(50 + rng.below(250) as u64)).await;
        let start = Instant::now();
        encode_query(&encoder, &format!("busy {query}")).await;
        samples.push(ms(start));
    }
    typed_searches(
        pool,
        index,
        &encoder,
        "typed_search_end_to_end_during_background",
    )
    .await;
    let during = background_jobs.load(Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(5)).await;
    let after_quiet = background_jobs.load(Ordering::Relaxed) - during;
    stop.store(true, Ordering::Relaxed);
    for worker in workers {
        worker.await.unwrap();
    }
    report(
        "query_embedding_during_background",
        samples,
        json!({ "background_jobs_done": during, "background_jobs_in_5s_after_searching": after_quiet, "rss_mib": round(rss_mib()), "rss_delta_mib": round(rss_mib() - rss_start) }),
    );
}

/// Whole searches as the field sends them, a pause like typing between them:
/// word search and query embedding together, until the JSON answer is ready.
async fn typed_searches(
    pool: &SqlitePool,
    index: &VectorIndex,
    encoder: &crate::media::embeddings::EmbeddingGemmaEncoder,
    case: &str,
) {
    let typed = [
        "s", "su", "sun", "suns", "sunse", "sunset", "h", "ha", "har", "harbour",
    ];
    let mut samples = Vec::new();
    let mut rng = Rng(11);
    for _ in 0..3 {
        for text in typed {
            tokio::time::sleep(Duration::from_millis(180 + rng.below(200) as u64)).await;
            let start = Instant::now();
            let outcome = crate::search::memory_search::search_memories_while_embedding(
                pool,
                index,
                &blocks(text),
                EMBEDDING_MODEL_KEY,
                async { Some(encode_query(encoder, text).await) },
                None,
                None,
            )
            .await
            .unwrap();
            serde_json::to_vec(&outcome).unwrap();
            samples.push(ms(start));
        }
    }
    report(case, samples, json!({ "searches": typed.len() * 3 }));
}

async fn encode_query(
    encoder: &crate::media::embeddings::EmbeddingGemmaEncoder,
    text: &str,
) -> Vec<f32> {
    encoder.encode_query(text).await.unwrap()
}

/// The desktop bench's queries against a copy of a bench library
/// (`NOSTUVA_BENCH_DB=<memories.db>`, opened read-only): the search command's
/// work up to its JSON answer, without IPC or the WebView.
///
/// ```sh
/// NOSTUVA_BENCH_DB=… cargo test --release --lib search::scale_bench::bench_library_queries -- --ignored --nocapture
/// ```
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "benchmark: needs NOSTUVA_BENCH_DB"]
async fn bench_library_queries() {
    let path = std::env::var("NOSTUVA_BENCH_DB").expect("NOSTUVA_BENCH_DB");
    let options = SqliteConnectOptions::new().filename(&path).read_only(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .expect("open bench library");
    let index = VectorIndex::new();
    let largest: (String, String) = sqlx::query_as(
        "SELECT s.id, s.slug FROM spaces s
         ORDER BY (SELECT count(*) FROM space_memories sm WHERE sm.space_id = s.id) DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let tag: String = sqlx::query_scalar(
        "SELECT tag_name FROM memory_tags GROUP BY tag_key ORDER BY count(*) DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let tag = format!("#{tag}");
    for text in [
        "tried",
        "n",
        "pa",
        "voi",
        "doing exercise",
        tag.as_str(),
        "type:video",
    ] {
        time_search(&pool, &index, &format!("library {text}"), text, None, None).await;
    }
    time_search(
        &pool,
        &index,
        &format!("library tried in {}", largest.1),
        "tried",
        Some(&largest.0),
        None,
    )
    .await;
    pool.close().await;
}

/// Where a whole-library filter answer spends its time (`NOSTUVA_BENCH_DB`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "benchmark: needs NOSTUVA_BENCH_DB"]
async fn bench_filter_phases() {
    let path = std::env::var("NOSTUVA_BENCH_DB").expect("NOSTUVA_BENCH_DB");
    let options = SqliteConnectOptions::new().filename(&path).read_only(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .unwrap();
    let tag: String = sqlx::query_scalar(
        "SELECT tag_key FROM memory_tags GROUP BY tag_key ORDER BY count(*) DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let held = crate::vault_locks::memory_shows_held_sql("m.id");
    let filter = format!("m.deleted_at IS NULL AND NOT {held} AND EXISTS (SELECT 1 FROM memory_tags mt WHERE mt.memory_id = m.id AND mt.tag_key = ?)");
    let index = "m.id, m.type, m.date_at, m.created_at, m.updated_at, m.is_pinned,
    (SELECT a.width FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id WHERE ma.memory_id = m.id ORDER BY ma.attachment_id LIMIT 1) AS width,
    (SELECT a.height FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id WHERE ma.memory_id = m.id ORDER BY ma.attachment_id LIMIT 1) AS height,
    (SELECT count(*) FROM memory_attachments ma WHERE ma.memory_id = m.id) AS attachment_count";
    let ordered =
        format!("SELECT {index} FROM memories m WHERE {filter} ORDER BY m.date_at DESC, m.id DESC");
    let cases = [
        ("ids_rows", format!("SELECT m.id FROM memories m WHERE {filter} ORDER BY m.date_at DESC, m.id DESC")),
        ("ids_json", format!("SELECT json_group_array(id) FROM (SELECT m.id FROM memories m WHERE {filter} ORDER BY m.date_at DESC, m.id DESC)")),
        ("index_rows", ordered.clone()),
        ("index_json_objects", format!("SELECT json_group_array(json_object('id', id, 'type', type, 'date_at', date_at, 'created_at', created_at, 'updated_at', updated_at, 'is_pinned', is_pinned, 'width', width, 'height', height, 'attachment_count', attachment_count)) FROM ({ordered})")),
        ("index_json_arrays", format!("SELECT json_group_array(json_array(id, type, date_at, created_at, updated_at, is_pinned, width, height, attachment_count)) FROM ({ordered})")),
    ];
    for (case, sql) in cases {
        let mut samples = Vec::new();
        let mut parse = Vec::new();
        let mut size = 0;
        for run in 0..runs() + 3 {
            let start = Instant::now();
            let rows = sqlx::query(&sql).bind(&tag).fetch_all(&pool).await.unwrap();
            let fetched = ms(start);
            let start = Instant::now();
            if case == "ids_json" {
                let text: &str = rows[0].get(0);
                size = text.len();
                let parsed: Vec<String> = serde_json::from_str(text).unwrap();
                serde_json::to_vec(&parsed).unwrap();
            } else if case.ends_with("objects") || case.ends_with("arrays") {
                size = rows[0].get::<&str, _>(0).len();
            } else {
                size = rows.len();
            }
            if run >= 3 {
                samples.push(fetched);
                parse.push(ms(start));
            }
        }
        let p = stats(parse);
        report(
            &format!("phase {case}"),
            samples,
            json!({ "size": size, "parse_reserialize_p50_ms": round(p.p50) }),
        );
    }
    pool.close().await;
}

macro_rules! timed {
    ($body:expr) => {{
        let mut samples = Vec::new();
        for run in 0..runs() + 3 {
            let start = Instant::now();
            let _ = $body;
            if run >= 3 {
                samples.push(ms(start));
            }
        }
        let s = stats(samples);
        json!({ "p50": round(s.p50), "p95": round(s.p95) })
    }};
}

/// Where each desktop bench query spends its time in Rust (`NOSTUVA_BENCH_DB`,
/// and `NOSTUVA_MEASURE_MODELS=<models dir>` for the query embedding): word
/// ranking, raw FTS, vector search, card rows and the JSON answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "benchmark: needs NOSTUVA_BENCH_DB"]
async fn bench_search_phases() {
    use crate::search::memory_search::{hydrate_ids, lexical_ids_for, RESULT_CARDS};
    let path = std::env::var("NOSTUVA_BENCH_DB").expect("NOSTUVA_BENCH_DB");
    let options = SqliteConnectOptions::new().filename(&path).read_only(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .expect("open bench library");
    let index = VectorIndex::new();
    let start = Instant::now();
    index.ensure_rebuilt(&pool).await.unwrap();
    println!(
        "{}",
        json!({ "event": "vector_index_rebuilt", "ms": round(ms(start)), "vectors": index.len(EMBEDDING_MODEL_KEY) })
    );
    let encoder = std::env::var("NOSTUVA_MEASURE_MODELS").ok().map(|dir| {
        crate::media::embeddings::EmbeddingGemmaEncoder::new(
            std::path::Path::new(&dir).join("embeddinggemma2"),
        )
    });
    if let Some(encoder) = &encoder {
        let start = Instant::now();
        encode_query(encoder, "warm up").await;
        println!(
            "{}",
            json!({ "event": "query_model_loaded", "ms": round(ms(start)) })
        );
    }
    let queries = [
        "i",
        "hi",
        "sch",
        "voi",
        "artist",
        "nebula",
        "bunny",
        "impression",
        "john barry",
        "#space",
        "type:video",
        "n",
        "pa",
        "tried",
    ];
    for text in queries {
        let blocks = blocks(text);
        let words = crate::search::memory_search::semantic_words(&blocks);
        let (embedding, embed_first) = match (&encoder, words.is_empty()) {
            (Some(encoder), false) => {
                let start = Instant::now();
                let embedding = encode_query(encoder, &words).await;
                (Some(embedding), Some(round(ms(start))))
            }
            _ => (None, None),
        };
        let embed_again = match (&encoder, words.is_empty()) {
            (Some(encoder), false) => Some(timed!(encode_query(encoder, &words).await)),
            _ => None,
        };
        let semantic = || {
            embedding.as_deref().map(|embedding| SemanticQuery {
                model_key: EMBEDDING_MODEL_KEY,
                embedding,
            })
        };
        let outcome = search_memories(&pool, &index, &blocks, semantic(), None, None)
            .await
            .unwrap();
        let first: Vec<String> = outcome.ids.iter().take(RESULT_CARDS).cloned().collect();
        let encoded = serde_json::to_vec(&outcome).unwrap();
        let expression = format!("\"{text}\"*");
        let concurrent = match (&encoder, words.is_empty()) {
            (Some(encoder), false) => Some(timed!(
                crate::search::memory_search::search_memories_while_embedding(
                    &pool,
                    &index,
                    &blocks,
                    EMBEDDING_MODEL_KEY,
                    async { Some(encode_query(encoder, &words).await) },
                    None,
                    None,
                )
                .await
                .unwrap()
            )),
            _ => None,
        };
        let report = json!({
            "query": text,
            "results": outcome.ids.len(),
            "cards": outcome.memories.len(),
            "json_kib": encoded.len() / 1024,
            "embed_first_ms": embed_first,
            "embed_again": embed_again,
            "total_word_only": timed!(search_memories(&pool, &index, &blocks, None, None, None).await.unwrap()),
            "total_with_embedding": timed!(search_memories(&pool, &index, &blocks, semantic(), None, None).await.unwrap()),
            "total_embedding_concurrent": concurrent,
            "lexical_200": timed!(lexical_ids_for(&pool, &blocks, 200).await),
            "fts_rank_200": timed!(sqlx::query("SELECT rowid FROM memories_fts WHERE memories_fts MATCH ? ORDER BY rank LIMIT 200").bind(&expression).fetch_all(&pool).await),
            "fts_unranked_200": timed!(sqlx::query("SELECT rowid FROM memories_fts WHERE memories_fts MATCH ? LIMIT 200").bind(&expression).fetch_all(&pool).await),
            "fts_matches": sqlx::query_scalar::<_, i64>("SELECT count(*) FROM memories_fts WHERE memories_fts MATCH ?").bind(&expression).fetch_one(&pool).await.ok(),
            "vector_200": embedding.as_deref().map(|embedding| timed!(index.search_relevant(EMBEDDING_MODEL_KEY, embedding, 200).unwrap())),
            "hydrate_cards": timed!(hydrate_ids(&pool, first.clone()).await.unwrap()),
            "serialize": timed!(serde_json::to_vec(&outcome).unwrap()),
        });
        println!("{report}");
    }
    pool.close().await;
}
