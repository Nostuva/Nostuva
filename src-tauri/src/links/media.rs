//! Direct media links: a saved URL that serves an image, PDF, audio or video file is
//! downloaded to a temporary file, checked by its bytes and promoted in place to a native memory.

use std::io::Read;
use std::path::{Path, PathBuf};

use sqlx::{Row, SqlitePool};

use super::capture::{CaptureCancellation, CaptureRequest, CaptureTarget};
use super::model::LinkDetails;
use crate::commands::ingest;
use crate::privacy::LocationChoice;

pub(crate) const MAX_DOWNLOAD_BYTES: u64 = ingest::MAX_PATH_INGEST_BYTES;
const SNIFF_BYTES: usize = 256;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Promotion {
    Promoted { mime_type: &'static str },
    NotMedia,
    SourceChanged,
    NotAdmitted,
}

/// The file's own bytes decide its type; HTML, SVG, scripts and anything unknown return None.
pub(crate) fn sniff(head: &[u8]) -> Option<&'static str> {
    let at = |offset: usize, magic: &[u8]| head.get(offset..offset + magic.len()) == Some(magic);
    if at(0, b"\xFF\xD8\xFF") {
        Some("image/jpeg")
    } else if at(0, b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        Some("image/gif")
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some("image/webp")
    } else if at(0, b"RIFF") && at(8, b"WAVE") {
        Some("audio/wav")
    } else if at(0, b"RIFF") && at(8, b"AVI ") {
        Some("video/x-msvideo")
    } else if at(0, b"II*\0") || at(0, b"MM\0*") {
        Some("image/tiff")
    } else if at(0, b"%PDF-") {
        Some("application/pdf")
    } else if at(0, b"fLaC") {
        Some("audio/flac")
    } else if at(0, b"OggS") {
        Some("audio/ogg")
    } else if at(0, b"ID3") {
        Some("audio/mpeg")
    } else if is_adts(head) {
        Some("audio/aac")
    } else if is_mpeg_audio(head) {
        Some("audio/mpeg")
    } else if at(0, b"\x1A\x45\xDF\xA3") {
        Some(if head.windows(4).any(|window| window == b"webm") {
            "video/webm"
        } else {
            "video/x-matroska"
        })
    } else if at(4, b"ftyp") {
        sniff_ftyp(head)
    } else {
        None
    }
}

/// A raw MPEG-1/2 Layer II or III frame header. Layer I and reserved fields are refused, which
/// also keeps a UTF-16 byte-order mark (`FF FE`) from passing as audio.
fn is_mpeg_audio(head: &[u8]) -> bool {
    let [0xFF, second, third, _, ..] = *head else {
        return false;
    };
    let layer = second & 0x06;
    second & 0xE0 == 0xE0
        && second & 0x18 != 0x08
        && layer != 0
        && layer != 0x06
        && third & 0xF0 != 0xF0
        && third & 0x0C != 0x0C
}

/// An ADTS AAC frame header with a valid sampling rate and a frame at least as long as itself.
fn is_adts(head: &[u8]) -> bool {
    let [0xFF, second, third, fourth, fifth, sixth, _, ..] = *head else {
        return false;
    };
    let frame_length =
        (usize::from(fourth & 0x03) << 11) | (usize::from(fifth) << 3) | usize::from(sixth >> 5);
    second & 0xF6 == 0xF0 && (third >> 2) & 0x0F < 13 && frame_length >= 7
}

const MP4_BRANDS: [&[u8; 4]; 19] = [
    b"isom", b"iso2", b"iso3", b"iso4", b"iso5", b"iso6", b"iso8", b"iso9", b"mp41", b"mp42",
    b"mp71", b"avc1", b"dash", b"mmp4", b"MSNV", b"M4V ", b"M4VH", b"M4VP", b"XAVC",
];

fn sniff_ftyp(head: &[u8]) -> Option<&'static str> {
    let size = u32::from_be_bytes(head.get(..4)?.try_into().ok()?) as usize;
    if size < 16 || size % 4 != 0 || size > 1024 || head.len() < 16 {
        return None;
    }
    let major = head.get(8..12)?;
    let compatible = head.get(16..size.min(head.len())).unwrap_or_default();
    let brands: Vec<&[u8]> = std::iter::once(major)
        .chain(compatible.chunks_exact(4))
        .collect();
    let has = |names: &[&[u8; 4]]| {
        brands
            .iter()
            .any(|brand| names.iter().any(|name| *brand == name.as_slice()))
    };
    use crate::media::location::{AVIF_BRANDS, HEIC_BRANDS, HEIF_BRANDS};
    if has(&AVIF_BRANDS) {
        Some("image/avif")
    } else if has(&HEIC_BRANDS) {
        Some("image/heic")
    } else if has(&HEIF_BRANDS) {
        Some("image/heif")
    } else {
        match major {
            b"M4A " | b"M4B " | b"M4P " | b"F4A " => Some("audio/mp4"),
            b"qt  " => Some("video/quicktime"),
            brand if brand.starts_with(b"3g") => Some("video/3gpp"),
            _ if has(&MP4_BRANDS) => Some("video/mp4"),
            _ => None,
        }
    }
}

/// One job runs at a time, so anything left in the download directory is from an interrupted run.
pub(super) fn temp_file(directory: &Path) -> Result<tempfile::NamedTempFile, String> {
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("Could not prepare the download folder: {error}"))?;
    if let Ok(entries) = std::fs::read_dir(directory) {
        for entry in entries.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    tempfile::Builder::new()
        .prefix("link-")
        .suffix(".part")
        .tempfile_in(directory)
        .map_err(|error| format!("Could not create a download file: {error}"))
}

fn read_head(path: &Path) -> Result<Vec<u8>, String> {
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    std::fs::File::open(path)
        .and_then(|file| file.take(SNIFF_BYTES as u64).read_to_end(&mut head))
        .map_err(|error| format!("Could not read the downloaded file: {error}"))?;
    Ok(head)
}

fn file_name(final_url: &str, mime_type: &str) -> String {
    let segment = reqwest::Url::parse(final_url)
        .ok()
        .and_then(|url| url.path_segments()?.next_back().map(percent_decode))
        .map(|name| name.trim().to_string())
        .filter(|name| {
            !matches!(name.as_str(), "" | "." | "..")
                && !name.contains(['/', '\\'])
                && !name.chars().any(char::is_control)
        });
    let name = segment.unwrap_or_else(|| {
        format!(
            "download.{}",
            crate::storage_paths::extension_for_mime(mime_type)
        )
    });
    name.chars().take(255).collect()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Replaces the link with the native memory for the downloaded file, keeping its id, source URL,
/// user fields and date. Every check that could have changed while downloading is repeated inside
/// the write transaction.
#[allow(clippy::too_many_arguments)]
pub(super) async fn promote(
    pool: &SqlitePool,
    attachments: &Path,
    request: &CaptureRequest,
    cancellation: &CaptureCancellation,
    expected: &LinkDetails,
    downloaded: PathBuf,
    final_url: &str,
) -> Result<Promotion, String> {
    let CaptureTarget::Ordinary { memory_id } = &request.target else {
        return Err("Protected links cannot be promoted".into());
    };
    let head_path = downloaded.clone();
    let head = tokio::task::spawn_blocking(move || read_head(&head_path))
        .await
        .map_err(|error| error.to_string())??;
    let Some(mime_type) = sniff(&head) else {
        return Ok(Promotion::NotMedia);
    };
    cancellation.check()?;
    // Only images are rewritten (location, display copy, thumbnail); anything else is hashed and
    // copied from the temporary file without holding up to 500 MiB in RAM.
    let image = mime_type.starts_with("image/");
    let (bytes, hash, byte_size) = if image {
        let bytes = tokio::fs::read(&downloaded)
            .await
            .map_err(|error| format!("Could not read the downloaded file: {error}"))?;
        // Remove a photo's location unless Privacy is set to always keep it; never wait on Ask.
        let bytes = crate::privacy::prepare_for_storage(
            pool,
            bytes,
            mime_type,
            Some(LocationChoice::Remove),
        )
        .await?;
        let hash = ingest::compute_hash(&bytes);
        let byte_size = bytes.len() as u64;
        (Some(bytes), hash, byte_size)
    } else {
        let path = downloaded.clone();
        let (hash, byte_size) = tokio::task::spawn_blocking(move || hash_file(&path))
            .await
            .map_err(|error| error.to_string())??;
        (None, hash, byte_size)
    };
    let source = match &bytes {
        Some(bytes) => ingest::AttachmentSource::Bytes(bytes),
        None => ingest::AttachmentSource::File(&downloaded),
    };
    cancellation.check()?;
    let name = file_name(final_url, mime_type);
    let prepared = match (&bytes, ingest::find_attachment(pool, &hash).await?) {
        (Some(bytes), None) => Some(ingest::prepare_attachment(bytes, mime_type).await),
        _ => None,
    };
    let kind = ingest::memory_type_for_mime(mime_type);

    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| error.to_string())?;
    cancellation.check()?;
    if !super::store::completion_matches(&mut transaction, request).await? {
        return Ok(Promotion::SourceChanged);
    }
    crate::vault_locks::ensure_memory_open(&mut *transaction, memory_id).await?;
    if !fetching_enabled(&mut transaction).await? {
        return Ok(Promotion::NotAdmitted);
    }
    let row = sqlx::query("SELECT payload_json, body FROM memories WHERE id = $1")
        .bind(memory_id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    let details: LinkDetails = row
        .get::<Option<String>, _>("payload_json")
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| "Invalid link details")?
        .unwrap_or_default();
    if !super::sink::baseline_matches(&details, expected, false) {
        return Ok(Promotion::SourceChanged);
    }
    let mut write = ingest::store_attachment(
        &mut transaction,
        attachments,
        prepared,
        source,
        &hash,
        mime_type,
        byte_size,
        Some(&name),
    )
    .await?;
    super::sink::detach_removed(
        &mut transaction,
        memory_id,
        &details,
        &LinkDetails::default(),
        row.get::<Option<String>, _>("body").as_deref(),
    )
    .await?;
    sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id, position) VALUES ($1, $2, 0) ON CONFLICT(memory_id, attachment_id) DO NOTHING")
        .bind(memory_id)
        .bind(&write.stored.id)
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    super::sink::clear_derived(&mut transaction, memory_id, true).await?;
    // Captions and colours of an earlier page capture describe the page, not the file.
    for statement in [
        "DELETE FROM memory_colors WHERE memory_id = $1",
        "DELETE FROM memory_signals WHERE memory_id = $1",
    ] {
        sqlx::query(statement)
            .bind(memory_id)
            .execute(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
    }
    let document = kind == "document";
    let payload = document.then(|| {
        serde_json::json!({"name": name, "size": byte_size, "mime_type": mime_type}).to_string()
    });
    sqlx::query("UPDATE memories SET type = $2, payload_json = $3, title = CASE WHEN $4 THEN COALESCE(title, $5) ELSE title END, updated_at = $6 WHERE id = $1")
        .bind(memory_id)
        .bind(kind)
        .bind(payload)
        .bind(document)
        .bind(&name)
        .bind(chrono::Utc::now().timestamp_millis())
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("DELETE FROM link_capture_jobs WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    cancellation.check()?;
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    write.committed(attachments)?;
    log::info!("Promoted link memory [{memory_id}] to {kind} mime={mime_type} size={byte_size}B");
    Ok(Promotion::Promoted { mime_type })
}

fn hash_file(path: &Path) -> Result<(String, u64), String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("Could not read the downloaded file: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    let mut byte_size = 0u64;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("Could not read the downloaded file: {error}"))?;
        if read == 0 {
            return Ok((hex::encode(hasher.finalize()), byte_size));
        }
        hasher.update(&buffer[..read]);
        byte_size += read as u64;
    }
}

async fn fetching_enabled(connection: &mut sqlx::SqliteConnection) -> Result<bool, String> {
    let enabled: Option<String> = sqlx::query_scalar("SELECT value FROM app_meta WHERE key = $1")
        .bind(super::store::FETCH_ENABLED_KEY)
        .fetch_optional(connection)
        .await
        .map_err(|error| error.to_string())?;
    Ok(enabled.as_deref() != Some("false"))
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
