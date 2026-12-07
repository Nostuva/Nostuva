use crate::migrations::REGISTRY;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::path::Path;

pub async fn open_pool(path: &Path) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("open test database")
}

pub async fn apply_migrations(pool: &SqlitePool) {
    for spec in REGISTRY {
        sqlx::raw_sql(spec.sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("apply migration {}: {}", spec.version, e));
    }
}

pub async fn migrated_pool(path: &Path) -> SqlitePool {
    let pool = open_pool(path).await;
    apply_migrations(&pool).await;
    pool
}

pub async fn record_applied_migrations(pool: &SqlitePool) {
    sqlx::query("CREATE TABLE IF NOT EXISTS _sqlx_migrations (version BIGINT PRIMARY KEY, description TEXT NOT NULL, installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, success BOOLEAN NOT NULL, checksum BLOB NOT NULL, execution_time BIGINT NOT NULL)")
        .execute(pool).await.expect("create migration history");
    for migration in crate::migrations::sqlx_migrator(REGISTRY).iter() {
        sqlx::query("INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) VALUES (?, ?, 1, ?, 0)")
            .bind(migration.version)
            .bind(migration.description.as_ref())
            .bind(migration.checksum.as_ref())
            .execute(pool).await.expect("record migration");
    }
}

pub async fn migrated_pool_with_history(path: &Path) -> SqlitePool {
    let pool = migrated_pool(path).await;
    record_applied_migrations(&pool).await;
    pool
}

pub async fn insert_memory(pool: &SqlitePool, id: &str, title: Option<&str>, body: Option<&str>) {
    sqlx::query("INSERT INTO memories (id, type, title, body) VALUES ($1, 'note', $2, $3)")
        .bind(id)
        .bind(title)
        .bind(body)
        .execute(pool)
        .await
        .expect("insert memory");
}

pub async fn insert_signal(
    pool: &SqlitePool,
    memory_id: &str,
    signal_type: &str,
    producer: &str,
    data: serde_json::Value,
) {
    sqlx::query(
        "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json) VALUES ($1, $2, $3, $4)",
    )
    .bind(memory_id)
    .bind(signal_type)
    .bind(producer)
    .bind(data.to_string())
    .execute(pool)
    .await
    .expect("insert signal");
}

pub async fn insert_embedding(pool: &SqlitePool, memory_id: &str, producer: &str, vector: &[f32]) {
    sqlx::query(
        "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json, model_id, dimension) VALUES ($1, 'embedding', $2, $3, $2, $4)",
    )
    .bind(memory_id)
    .bind(producer)
    .bind(serde_json::json!({ "embedding": vector, "modality": "image" }).to_string())
    .bind(vector.len() as i64)
    .execute(pool)
    .await
    .expect("insert embedding");
}

pub fn launch_vector(leading: &[f32]) -> Vec<f32> {
    let mut vector = leading.to_vec();
    vector.resize(crate::media::embeddings::EMBEDDING_DIM, 0.0);
    vector
}

pub async fn add_tag(pool: &SqlitePool, memory_id: &str, tag: &str) {
    sqlx::query("INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ($1, $2, $3)")
        .bind(memory_id)
        .bind(tag)
        .bind(crate::tags::tag_key(tag))
        .execute(pool)
        .await
        .expect("add tag");
}

pub async fn soft_delete(pool: &SqlitePool, memory_id: &str) {
    sqlx::query("UPDATE memories SET deleted_at = 1 WHERE id = $1")
        .bind(memory_id)
        .execute(pool)
        .await
        .expect("soft delete");
}

pub async fn create_space_with(pool: &SqlitePool, space_id: &str, memory_id: &str) {
    sqlx::query("INSERT INTO spaces (id, name, slug) VALUES ($1, $1, $1)")
        .bind(space_id)
        .execute(pool)
        .await
        .expect("create space");
    sqlx::query("INSERT INTO space_memories (space_id, memory_id) VALUES ($1, $2)")
        .bind(space_id)
        .bind(memory_id)
        .execute(pool)
        .await
        .expect("add to space");
}

pub fn png_of(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8, 255])
    });
    let mut out = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

pub const FILE_MAGICS: [(&str, &[u8]); 6] = [
    ("png", b"\x89PNG\r\n\x1a\n"),
    ("webp", b"WEBPVP8"),
    ("mp4", b"ftypisom"),
    ("pdf", b"%PDF-1."),
    ("ogg", b"OggS\x00\x02"),
    ("jpeg", b"\xff\xd8\xff\xe0\x00\x10JFIF"),
];

const RIFF_FORM_TYPES: [&[u8; 4]; 3] = [b"WEBP", b"WAVE", b"AVI "];
const SEALED_OBJECTS_DIR: &str = "local/attachments/vault/objects";
const FIXTURE_PROBE_LEN: usize = 32;
const AEAD_TAG_LEN: usize = 16;

pub fn fixture_probe(fixture: &[u8]) -> &[u8] {
    assert!(
        fixture.len() >= 2 * FIXTURE_PROBE_LEN,
        "a fixture must be long enough to carry a distinctive probe"
    );
    let start = fixture.len() / 2 - FIXTURE_PROBE_LEN / 2;
    &fixture[start..start + FIXTURE_PROBE_LEN]
}

pub fn magics_and<'a>(name: &'a str, fixture: &'a [u8]) -> Vec<(&'a str, &'a [u8])> {
    let mut probes: Vec<(&str, &[u8])> = FILE_MAGICS.to_vec();
    probes.push((name, fixture_probe(fixture)));
    probes
}

pub fn is_sealed_object_frame(bytes: &[u8]) -> bool {
    let Ok(header) = crate::vault::inspect_object_header(bytes) else {
        return false;
    };
    let expected = crate::vault::OBJECT_HEADER_LEN as u64
        + header.padded_plaintext_len
        + AEAD_TAG_LEN as u64 * header.chunk_count as u64;
    bytes.len() as u64 == expected
}

fn has_riff_container(bytes: &[u8]) -> bool {
    bytes.windows(12).any(|window| {
        &window[..4] == b"RIFF"
            && RIFF_FORM_TYPES
                .iter()
                .any(|form_type| &window[8..] == form_type.as_slice())
    })
}

pub fn leak_kinds(bytes: &[u8], magics: &[(&str, &[u8])], sealed_frame: bool) -> Vec<String> {
    let mut kinds = Vec::new();
    if sealed_frame && !is_sealed_object_frame(bytes) {
        kinds.push("malformed-frame".to_string());
    }
    for (name, needle) in magics {
        if bytes.windows(needle.len()).any(|window| window == *needle) {
            kinds.push(name.to_string());
        }
    }
    if has_riff_container(bytes) {
        kinds.push("riff".to_string());
    }
    kinds
}

pub fn magic_hits(root: &Path, magics: &[(&str, &[u8])]) -> Vec<String> {
    let mut hits = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let sealed_frame = relative.starts_with(SEALED_OBJECTS_DIR);
            for kind in leak_kinds(&bytes, magics, sealed_frame) {
                hits.push(format!("{kind}: {}", relative.display()));
            }
        }
    }
    hits.sort();
    hits
}
