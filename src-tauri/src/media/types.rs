use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SignalType {
    ColorPalette,
    ObjectDetection,
    Embedding,
    OCR,
    Caption,
    TagSynthesis,
    VlmTagging,
}

impl fmt::Display for SignalType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SignalType::ColorPalette => write!(f, "color_palette"),
            SignalType::ObjectDetection => write!(f, "object_detection"),
            SignalType::Embedding => write!(f, "embedding"),
            SignalType::OCR => write!(f, "ocr"),
            SignalType::Caption => write!(f, "caption"),
            SignalType::TagSynthesis => write!(f, "tag_synthesis"),
            SignalType::VlmTagging => write!(f, "vlm_tagging"),
        }
    }
}

impl SignalType {
    #[allow(dead_code)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "color_palette" => Some(SignalType::ColorPalette),
            "object_detection" => Some(SignalType::ObjectDetection),
            "embedding" => Some(SignalType::Embedding),
            "ocr" => Some(SignalType::OCR),
            "caption" => Some(SignalType::Caption),
            "tag_synthesis" => Some(SignalType::TagSynthesis),
            "vlm_tagging" => Some(SignalType::VlmTagging),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Signal {
    pub id: String,
    pub memory_id: String,
    pub signal_type: SignalType,
    pub producer: String,
    pub confidence: Option<f32>,
    pub data: serde_json::Value,
    pub version: Option<String>,
    pub model_id: Option<String>,
    pub dimension: Option<i64>,
    pub created_at: i64,
}

impl Signal {
    pub fn new(
        memory_id: String,
        signal_type: SignalType,
        producer: String,
        data: serde_json::Value,
    ) -> Self {
        let created_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;

        let mut signal = Self {
            id: String::new(),
            memory_id,
            signal_type,
            producer,
            confidence: None,
            data,
            version: None,
            model_id: None,
            dimension: None,
            created_at,
        };
        signal.refresh_identity();
        signal
    }

    pub fn with_confidence(mut self, confidence: f32) -> Self {
        self.confidence = Some(confidence);
        self
    }

    pub fn with_version(mut self, version: String) -> Self {
        self.version = Some(version);
        self.refresh_identity();
        self
    }

    pub fn with_producer(mut self, producer: String) -> Self {
        self.producer = producer;
        self.refresh_identity();
        self
    }

    fn refresh_identity(&mut self) {
        let mut identity = Sha256::new();
        identity.update(b"nostuva:signal:v1");
        identity.update([u8::from(self.version.is_some())]);
        for part in [
            self.memory_id.as_str(),
            &self.signal_type.to_string(),
            self.producer.as_str(),
            self.version.as_deref().unwrap_or(""),
        ] {
            identity.update((part.len() as u64).to_be_bytes());
            identity.update(part.as_bytes());
        }
        self.id = hex::encode(identity.finalize());
    }

    pub fn with_vector_metadata(mut self, model_id: &str, dimension: usize) -> Self {
        self.model_id = Some(model_id.to_string());
        self.dimension = Some(dimension as i64);
        self
    }
}

#[async_trait::async_trait]
pub trait SignalProducer: Send + Sync {
    async fn produce(&self, memory_id: &str, file_path: &str) -> Result<Vec<Signal>, String>;

    fn producer_id(&self) -> &str;

    fn version(&self) -> &str;

    #[allow(dead_code)]
    fn signal_type(&self) -> SignalType;
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    fn reading(memory_id: &str) -> Signal {
        Signal::new(
            memory_id.to_string(),
            SignalType::OCR,
            "local:ocr".to_string(),
            serde_json::json!({"text":"Words"}),
        )
        .with_version("v1".to_string())
    }

    #[test]
    fn derived_signal_identity_uses_memory_kind_producer_and_version() {
        let first = reading("memory-a");
        let mut repeated = reading("memory-a");
        repeated.created_at += 100;
        repeated.data = serde_json::json!({"text":"New words"});
        assert_eq!(first.id, repeated.id);
        assert_ne!(first.id, reading("memory-b").id);
        assert_ne!(
            first.id,
            reading("memory-a").with_version("v2".to_string()).id
        );
        assert_ne!(
            reading("memory-a")
                .with_producer("local:ocr:phone".to_string())
                .id,
            reading("memory-a")
                .with_producer("local:ocr:desktop".to_string())
                .id,
        );
        let other_kind = Signal::new(
            "memory-a".to_string(),
            SignalType::Caption,
            "local:ocr".to_string(),
            serde_json::json!({"text":"Words"}),
        )
        .with_version("v1".to_string());
        assert_ne!(first.id, other_kind.id);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorPaletteData {
    pub colors: Vec<ColorInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorInfo {
    pub hex: String,
    pub rgb: [u8; 3],
    pub lab: [f32; 3],
    pub weight: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingData {
    pub embedding: Vec<f32>,
    pub modality: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OCRData {
    pub text: String,
    pub language: Option<String>,
    pub confidence: f32,
    pub regions: Vec<OCRRegion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OCRRegion {
    pub bbox: [f32; 4],
    pub text: String,
    pub confidence: f32,
}

#[cfg(feature = "captions")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionData {
    pub text: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VlmTagData {
    pub tags: Vec<VlmTag>,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VlmTag {
    pub name: String,
    pub category: String,
    pub confidence: f32,
}
