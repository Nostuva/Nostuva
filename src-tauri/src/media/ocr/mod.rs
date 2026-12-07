#[cfg(any(target_os = "macos", target_os = "ios"))]
mod apple;
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
mod ppocr;
#[cfg(any(target_os = "macos", target_os = "ios"))]
use apple as backend;
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
use ppocr as backend;

use crate::media::{OCRData, OCRRegion, Signal, SignalType};
use std::path::{Path, PathBuf};

pub const OCR_PRODUCER: &str = backend::PRODUCER;
pub const OCR_MODEL_VERSION: &str = backend::MODEL_VERSION;
pub const DETECTOR_FILE: &str = "detector.onnx";
pub const RECOGNIZER_FILE: &str = "recognizer.onnx";

#[derive(Clone, Debug)]
pub struct ModelFiles {
    pub detector: PathBuf,
    pub recognizer: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecognizedLine {
    pub bounds: [f32; 4],
    pub text: String,
    pub confidence: f32,
}

impl ModelFiles {
    pub fn in_directory(directory: &Path) -> Self {
        Self {
            detector: directory.join(DETECTOR_FILE),
            recognizer: directory.join(RECOGNIZER_FILE),
        }
    }

    pub fn present(&self) -> bool {
        !backend::REQUIRES_MODEL_FILES || (self.detector.is_file() && self.recognizer.is_file())
    }
}

pub async fn read_text(files: ModelFiles, image_path: &str) -> Result<OCRData, String> {
    let image_path = image_path.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let image = super::display::open_for_analysis(Path::new(&image_path))
            .map_err(|e| format!("Failed to open image: {}", e))?;
        let lines = backend::recognize_lines(&image, &files)?;
        Ok(reading(reading_order(lines)))
    })
    .await
    .map_err(|e| format!("OCR task panicked: {}", e))?
}

pub fn ocr_signal(memory_id: &str, data: &OCRData) -> Result<Signal, String> {
    let data_json =
        serde_json::to_value(data).map_err(|e| format!("Failed to serialize OCR: {}", e))?;
    Ok(Signal::new(
        memory_id.to_string(),
        SignalType::OCR,
        OCR_PRODUCER.to_string(),
        data_json,
    )
    .with_confidence(data.confidence)
    .with_version(OCR_MODEL_VERSION.to_string()))
}

fn reading(lines: Vec<RecognizedLine>) -> OCRData {
    let confidence = if lines.is_empty() {
        0.0
    } else {
        lines.iter().map(|line| line.confidence).sum::<f32>() / lines.len() as f32
    };
    OCRData {
        text: lines
            .iter()
            .map(|line| line.text.trim())
            .collect::<Vec<_>>()
            .join("\n"),
        language: None,
        confidence,
        regions: lines
            .into_iter()
            .map(|line| OCRRegion {
                bbox: line.bounds,
                text: line.text,
                confidence: line.confidence,
            })
            .collect(),
    }
}

fn reading_order(mut lines: Vec<RecognizedLine>) -> Vec<RecognizedLine> {
    let center = |line: &RecognizedLine| (line.bounds[1] + line.bounds[3]) / 2.0;
    let height = |line: &RecognizedLine| line.bounds[3] - line.bounds[1] + 1.0;
    lines.sort_by(|a, b| center(a).total_cmp(&center(b)));
    let mut rows: Vec<Vec<RecognizedLine>> = Vec::new();
    for line in lines {
        match rows.last_mut() {
            Some(row)
                if (center(&line) - center(&row[0])).abs()
                    < 0.5 * height(&row[0]).min(height(&line)) =>
            {
                row.push(line)
            }
            _ => rows.push(vec![line]),
        }
    }
    rows.into_iter()
        .flat_map(|mut row| {
            row.sort_by(|a, b| a.bounds[0].total_cmp(&b.bounds[0]));
            row
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x0: f32, y0: f32, text: &str) -> RecognizedLine {
        RecognizedLine {
            bounds: [x0, y0, x0 + 10.0, y0 + 10.0],
            text: text.to_string(),
            confidence: 0.9,
        }
    }

    #[test]
    fn lines_read_in_rows_from_left_to_right() {
        let ordered = reading_order(vec![
            line(50.0, 0.0, "b"),
            line(0.0, 30.0, "c"),
            line(0.0, 2.0, "a"),
        ]);

        let text: Vec<&str> = ordered.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(text, ["a", "b", "c"]);
    }

    #[test]
    fn a_reading_joins_lines_and_averages_confidence() {
        let reading = reading(vec![
            RecognizedLine {
                confidence: 0.6,
                ..line(0.0, 0.0, " first ")
            },
            RecognizedLine {
                confidence: 1.0,
                ..line(0.0, 40.0, "second")
            },
        ]);

        assert_eq!(reading.text, "first\nsecond");
        assert!((reading.confidence - 0.8).abs() < 1e-6);
        assert_eq!(reading.regions.len(), 2);
        assert_eq!(reading.regions[1].bbox, [0.0, 40.0, 10.0, 50.0]);
    }

    #[test]
    fn an_image_without_text_reads_as_empty() {
        let reading = reading(Vec::new());

        assert!(reading.text.is_empty());
        assert_eq!(reading.confidence, 0.0);
    }

    #[test]
    fn the_signal_is_an_ocr_signal_from_the_backend_producer() {
        let signal = ocr_signal("m", &reading(vec![line(0.0, 0.0, "hi")])).unwrap();

        assert_eq!(signal.signal_type, SignalType::OCR);
        assert_eq!(signal.producer, OCR_PRODUCER);
        assert_eq!(signal.data["text"], "hi");
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn vision_needs_no_model_files() {
        let dir = tempfile::tempdir().unwrap();

        assert!(ModelFiles::in_directory(dir.path()).present());
    }

    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    #[test]
    fn model_files_are_present_only_when_both_graphs_exist() {
        let dir = tempfile::tempdir().unwrap();
        let files = ModelFiles::in_directory(dir.path());
        assert!(!files.present());
        std::fs::write(&files.detector, b"x").unwrap();
        assert!(!files.present());
        std::fs::write(&files.recognizer, b"x").unwrap();
        assert!(files.present());
    }
}
