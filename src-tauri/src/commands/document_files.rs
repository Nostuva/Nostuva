#[cfg(target_os = "android")]
use base64::Engine;
use serde::Serialize;
#[cfg(target_os = "android")]
use std::io::Read;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub(crate) use android::{
    create_export_document, delete_created_document, export_picker_plugin, open_reader,
    pick_export_folder, write_document, ExportLocation,
};

pub const EMPTY_DOCUMENT: &str = "The selected document returned no data. Nothing was added.";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentChunk {
    bytes_base64: String,
    done: bool,
}

#[tauri::command]
pub async fn read_document_chunk(
    uri: String,
    offset: u64,
    len: usize,
) -> Result<DocumentChunk, String> {
    let len = len.clamp(1, 2 * 1024 * 1024);
    tauri::async_runtime::spawn_blocking(move || {
        let result = read_chunk(&uri, offset, len);
        if let Err(error) = &result {
            log::warn!("Document import read failed uri={uri} offset={offset}: {error}");
        }
        result
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(target_os = "android")]
fn read_chunk(uri: &str, offset: u64, len: usize) -> Result<DocumentChunk, String> {
    let mut reader = open_reader(uri)?;
    let skipped = std::io::copy(&mut reader.by_ref().take(offset), &mut std::io::sink())
        .map_err(|error| error.to_string())?;
    if skipped != offset {
        return Err("The selected document changed while it was being read".into());
    }
    let mut bytes = Vec::new();
    reader
        .take(len as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if offset == 0 && bytes.is_empty() {
        return Err(EMPTY_DOCUMENT.into());
    }
    Ok(DocumentChunk {
        done: bytes.len() < len,
        bytes_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

#[cfg(not(target_os = "android"))]
fn read_chunk(_uri: &str, _offset: u64, _len: usize) -> Result<DocumentChunk, String> {
    Err("Native document reads are available on Android".into())
}

pub(crate) fn read_all(uri: &str, limit: u64) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "android")]
    {
        let mut bytes = Vec::new();
        open_reader(uri)?
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.is_empty() {
            return Err(EMPTY_DOCUMENT.into());
        }
        if bytes.len() as u64 > limit {
            return Err("The selected document exceeds the import limit".into());
        }
        Ok(bytes)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (uri, limit);
        Err("Native document reads are available on Android".into())
    }
}
