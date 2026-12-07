use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::aggregate::{FileRecord, MemoryAggregateV1, PdfAnnotationRecord};

pub const LAYER_MIME: &str = "application/vnd.nostuva.pdf-annotations+json";
pub const MAX_LAYER_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_STROKE_WIDTH: f64 = 100.0;
pub const MAX_HEAD_SIZE: f64 = 10.0;
pub const STALE_LAYER: &str = "These annotations changed elsewhere. Reopen the PDF before saving.";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PdfAnnotationLayer {
    pub format: u32,
    pub pdf_delta_base64: String,
    pub shapes: Vec<PdfShape>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfShape {
    pub id: String,
    pub page: u32,
    #[serde(rename = "type")]
    pub kind: ShapeKind,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub color: String,
    pub opacity: f64,
    #[serde(
        default,
        rename = "strokeColor",
        skip_serializing_if = "Option::is_none"
    )]
    pub stroke_color: Option<String>,
    #[serde(
        default,
        rename = "strokeWidth",
        skip_serializing_if = "Option::is_none"
    )]
    pub stroke_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filled: Option<bool>,
    #[serde(default, rename = "headSize", skip_serializing_if = "Option::is_none")]
    pub head_size: Option<f64>,
    #[serde(
        default,
        rename = "headHeight",
        skip_serializing_if = "Option::is_none"
    )]
    pub head_height: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ShapeKind {
    #[serde(rename = "rect")]
    Rectangle,
    #[serde(rename = "ellipse")]
    Ellipse,
    #[serde(rename = "arrow")]
    Arrow,
    #[serde(rename = "line")]
    Line,
}

impl PdfAnnotationLayer {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_LAYER_BYTES {
            return Err("The PDF annotation layer is too large".to_string());
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_LAYER_BYTES {
            return Err("The PDF annotation layer is too large".to_string());
        }
        let layer: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        layer.validate()?;
        Ok(layer)
    }

    fn validate(&self) -> Result<(), String> {
        if self.format != 1 || self.shapes.len() > 100_000 {
            return Err("Unsupported PDF annotation layer".to_string());
        }
        STANDARD
            .decode(&self.pdf_delta_base64)
            .map_err(|e| e.to_string())?;
        let mut ids = std::collections::BTreeSet::new();
        for shape in &self.shapes {
            let colors_valid = std::iter::once(&shape.color)
                .chain(shape.stroke_color.iter())
                .all(|color| {
                    let hex = color.strip_prefix('#').unwrap_or("");
                    matches!(hex.len(), 3 | 6) && hex.bytes().all(|b| b.is_ascii_hexdigit())
                });
            let width_valid = shape.stroke_width.map_or(true, |width| {
                width.is_finite() && width > 0.0 && width <= MAX_STROKE_WIDTH
            });
            let head_valid = shape
                .head_size
                .into_iter()
                .chain(shape.head_height)
                .all(|size| size.is_finite() && size > 0.0 && size <= MAX_HEAD_SIZE);
            if shape.page == 0
                || shape.id.is_empty()
                || !ids.insert(&shape.id)
                || ![shape.x0, shape.y0, shape.x1, shape.y1, shape.opacity]
                    .iter()
                    .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
                || !colors_valid
                || !width_valid
                || !head_valid
            {
                return Err("Invalid PDF shape".to_string());
            }
        }
        Ok(())
    }
}

pub fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn revision<'a>(aggregate: &'a MemoryAggregateV1, original_hash: &str) -> Option<&'a str> {
    aggregate
        .pdf_annotations
        .iter()
        .find(|p| p.original_content_hash == original_hash)
        .map(|p| p.layer_content_hash.as_str())
}

pub fn update_aggregate(
    aggregate: &mut MemoryAggregateV1,
    original_hash: &str,
    expected: Option<&str>,
    file: FileRecord,
) -> Result<(), String> {
    if !aggregate
        .attachments
        .iter()
        .any(|a| a.content_hash == original_hash)
        || !aggregate
            .files
            .iter()
            .any(|f| f.content_hash == original_hash && f.mime_type == "application/pdf")
        || aggregate.memory.deleted_at.is_some()
    {
        return Err("PDF memory not found or deleted".to_string());
    }
    if revision(aggregate, original_hash) != expected {
        return Err(STALE_LAYER.to_string());
    }
    let previous = revision(aggregate, original_hash).map(str::to_string);
    aggregate
        .pdf_annotations
        .retain(|p| p.original_content_hash != original_hash);
    aggregate.pdf_annotations.push(PdfAnnotationRecord {
        original_content_hash: original_hash.to_string(),
        layer_content_hash: file.content_hash.clone(),
    });
    if let Some(previous) = previous {
        if !aggregate
            .pdf_annotations
            .iter()
            .any(|p| p.layer_content_hash == previous)
        {
            aggregate.files.retain(|f| f.content_hash != previous);
        }
    }
    if !aggregate
        .files
        .iter()
        .any(|f| f.content_hash == file.content_hash)
    {
        aggregate.files.push(file);
    }
    Ok(())
}

pub fn layer_file(bytes: &[u8]) -> FileRecord {
    FileRecord {
        content_hash: hash(bytes),
        mime_type: LAYER_MIME.to_string(),
        byte_size: bytes.len() as i64,
        width: None,
        height: None,
        original_name: None,
        created_at: crate::vault_write::now_ms(),
        thumbnail: None,
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BoundLayer {
    original_content_hash: String,
    owner_memory_id: String,
    layer: PdfAnnotationLayer,
}

pub fn bind_layer(bytes: &[u8], original: &str, owner: &str) -> Result<Vec<u8>, String> {
    let layer = BoundLayer {
        original_content_hash: original.to_string(),
        owner_memory_id: owner.to_string(),
        layer: PdfAnnotationLayer::decode(bytes)?,
    };
    let bytes = serde_json::to_vec(&layer).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_LAYER_BYTES {
        return Err("The PDF annotation layer is too large".to_string());
    }
    Ok(bytes)
}

pub fn decode_bound_layer(bytes: &[u8], original: &str) -> Result<PdfAnnotationLayer, String> {
    if bytes.len() > MAX_LAYER_BYTES {
        return Err("The PDF annotation layer is too large".to_string());
    }
    let bound: BoundLayer = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if bound.original_content_hash != original {
        return Err("PDF annotation layer belongs to another original".to_string());
    }
    bound.layer.validate()?;
    Ok(bound.layer)
}

pub fn preserve_layers(existing: &MemoryAggregateV1, draft: &mut MemoryAggregateV1) {
    draft.files.retain(|file| file.mime_type != LAYER_MIME);
    draft.pdf_annotations = existing
        .pdf_annotations
        .iter()
        .filter(|layer| {
            draft
                .attachments
                .iter()
                .any(|a| a.content_hash == layer.original_content_hash)
        })
        .cloned()
        .collect();
    for layer in &draft.pdf_annotations {
        if let Some(file) = existing
            .files
            .iter()
            .find(|file| file.content_hash == layer.layer_content_hash)
        {
            draft.files.push(file.clone());
        }
    }
    draft
        .files
        .sort_by(|a, b| a.content_hash.cmp(&b.content_hash));
    draft
        .files
        .dedup_by(|a, b| a.content_hash == b.content_hash);
}
