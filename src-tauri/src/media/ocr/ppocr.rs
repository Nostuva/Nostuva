use super::{ModelFiles, RecognizedLine};
use crate::media::ort_runtime;
use image::{imageops::FilterType, DynamicImage, GenericImageView};
use once_cell::sync::Lazy;
use ort::session::Session;
use ort::value::Tensor;
use std::path::Path;
use std::sync::Mutex;

const DETECTION_MAX_SIDE: u32 = 1600;
const DETECTION_THRESHOLD: f32 = 0.2;
const BOX_THRESHOLD: f32 = 0.4;
const UNCLIP_RATIO: f32 = 1.4;
const MIN_BOX_SIDE: u32 = 3;
const RECOGNITION_HEIGHT: u32 = 48;
const RECOGNITION_MIN_WIDTH: u32 = 8;
const RECOGNITION_MAX_WIDTH: u32 = 2048;
const DROP_SCORE: f32 = 0.5;
const DETECTION_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const DETECTION_STD: [f32; 3] = [0.229, 0.224, 0.225];
pub const REQUIRES_MODEL_FILES: bool = true;
pub const PRODUCER: &str = "local:ppocrv6_small";
pub const MODEL_VERSION: &str = "ppocrv6-small-v1";
const DICTIONARY: &str = include_str!("../../../models/PP-OCRv6-small-rec/dict.txt");

static DETECTOR: Lazy<Mutex<Option<Session>>> = Lazy::new(|| Mutex::new(None));
static RECOGNIZER: Lazy<Mutex<Option<Session>>> = Lazy::new(|| Mutex::new(None));
static CHARACTERS: Lazy<Vec<String>> =
    Lazy::new(|| DICTIONARY.lines().map(str::to_string).collect());

#[derive(Clone, Copy, Debug, PartialEq)]
struct TextBox {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

pub fn recognize_lines(
    image: &DynamicImage,
    models: &ModelFiles,
) -> Result<Vec<RecognizedLine>, String> {
    load(&DETECTOR, &models.detector)?;
    load(&RECOGNIZER, &models.recognizer)?;
    let boxes = detect(image)?;
    let mut lines = Vec::new();
    for boxed in boxes {
        let (text, confidence) = recognize(image, boxed)?;
        if confidence >= DROP_SCORE && !text.trim().is_empty() {
            lines.push(RecognizedLine {
                bounds: [
                    boxed.x0 as f32,
                    boxed.y0 as f32,
                    boxed.x1 as f32,
                    boxed.y1 as f32,
                ],
                text,
                confidence,
            });
        }
    }
    Ok(lines)
}

fn load(slot: &Mutex<Option<Session>>, path: &Path) -> Result<(), String> {
    let mut guard = slot.lock().map_err(|e| format!("Lock error: {}", e))?;
    if guard.is_none() {
        let session = ort_runtime::session_builder()?
            .commit_from_file(path)
            .map_err(|e| format!("Failed to load OCR model {}: {}", path.display(), e))?;
        *guard = Some(session);
    }
    Ok(())
}

fn detection_size(width: u32, height: u32) -> (u32, u32) {
    let scale = (DETECTION_MAX_SIDE as f64 / width.max(height) as f64).min(1.0);
    let to_multiple_of_32 = |value: f64| (((value / 32.0).round() as u32).max(1)) * 32;
    (
        to_multiple_of_32(width as f64 * scale),
        to_multiple_of_32(height as f64 * scale),
    )
}

fn bgr_planes(rgb: &image::RgbImage, mean: [f32; 3], std: [f32; 3]) -> Vec<f32> {
    let (width, height) = (rgb.width() as usize, rgb.height() as usize);
    let mut planes = vec![0f32; 3 * width * height];
    for (x, y, pixel) in rgb.enumerate_pixels() {
        for (plane, channel) in [2usize, 1, 0].into_iter().enumerate() {
            planes[plane * width * height + y as usize * width + x as usize] =
                (f32::from(pixel[channel]) / 255.0 - mean[plane]) / std[plane];
        }
    }
    planes
}

fn detect(image: &DynamicImage) -> Result<Vec<TextBox>, String> {
    let (width, height) = detection_size(image.width(), image.height());
    let rgb = image
        .resize_exact(width, height, FilterType::Triangle)
        .to_rgb8();
    let planes = bgr_planes(&rgb, DETECTION_MEAN, DETECTION_STD);
    let mut guard = DETECTOR.lock().map_err(|e| format!("Lock error: {}", e))?;
    let session = guard.as_mut().ok_or("OCR detector not loaded")?;
    let outputs = session
        .run(ort::inputs![
            "x" => Tensor::from_array(([1usize, 3, height as usize, width as usize], planes))
                .map_err(|e| format!("Failed to create detector input: {}", e))?
        ])
        .map_err(|e| format!("OCR detection failed: {}", e))?;
    let (shape, map) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Failed to extract detection map: {}", e))?;
    let (map_height, map_width) = (shape[2] as usize, shape[3] as usize);
    let scale_x = image.width() as f32 / map_width as f32;
    let scale_y = image.height() as f32 / map_height as f32;
    Ok(boxes_from_probability_map(map, map_width, map_height)
        .into_iter()
        .map(|boxed| TextBox {
            x0: (boxed.x0 as f32 * scale_x).floor() as u32,
            y0: (boxed.y0 as f32 * scale_y).floor() as u32,
            x1: ((boxed.x1 + 1) as f32 * scale_x)
                .ceil()
                .min(image.width() as f32) as u32
                - 1,
            y1: ((boxed.y1 + 1) as f32 * scale_y)
                .ceil()
                .min(image.height() as f32) as u32
                - 1,
        })
        .collect())
}

fn recognize(image: &DynamicImage, boxed: TextBox) -> Result<(String, f32), String> {
    let crop = image
        .view(
            boxed.x0,
            boxed.y0,
            boxed.x1 - boxed.x0 + 1,
            boxed.y1 - boxed.y0 + 1,
        )
        .to_image();
    let width = ((RECOGNITION_HEIGHT as f32 * crop.width() as f32 / crop.height() as f32).ceil()
        as u32)
        .clamp(RECOGNITION_MIN_WIDTH, RECOGNITION_MAX_WIDTH);
    let rgb = DynamicImage::ImageRgba8(crop)
        .resize_exact(width, RECOGNITION_HEIGHT, FilterType::Triangle)
        .to_rgb8();
    let planes = bgr_planes(&rgb, [0.5; 3], [0.5; 3]);
    let mut guard = RECOGNIZER
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;
    let session = guard.as_mut().ok_or("OCR recognizer not loaded")?;
    let outputs = session
        .run(ort::inputs![
            "x" => Tensor::from_array((
                [1usize, 3, RECOGNITION_HEIGHT as usize, width as usize],
                planes,
            ))
            .map_err(|e| format!("Failed to create recognizer input: {}", e))?
        ])
        .map_err(|e| format!("OCR recognition failed: {}", e))?;
    let (shape, logits) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Failed to extract recognition logits: {}", e))?;
    Ok(ctc_decode(
        logits,
        shape[1] as usize,
        shape[2] as usize,
        &CHARACTERS,
    ))
}

fn boxes_from_probability_map(map: &[f32], width: usize, height: usize) -> Vec<TextBox> {
    let mut visited = vec![false; width * height];
    let mut boxes = Vec::new();
    let mut stack = Vec::new();
    for start in 0..width * height {
        if visited[start] || map[start] <= DETECTION_THRESHOLD {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) =
            (start % width, start / width, start % width, start / width);
        visited[start] = true;
        stack.push(start);
        while let Some(index) = stack.pop() {
            let (x, y) = (index % width, index / width);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            for (dx, dy) in [
                (-1i64, 0i64),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
            ] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                    continue;
                }
                let next = ny as usize * width + nx as usize;
                if !visited[next] && map[next] > DETECTION_THRESHOLD {
                    visited[next] = true;
                    stack.push(next);
                }
            }
        }
        let (w, h) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
        let mut sum = 0f32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                sum += map[y * width + x];
            }
        }
        if sum / (w * h) < BOX_THRESHOLD {
            continue;
        }
        let distance = (w * h * UNCLIP_RATIO / (2.0 * (w + h))).round() as i64;
        let grow = |value: usize, delta: i64, limit: usize| {
            (value as i64 + delta).clamp(0, limit as i64 - 1) as u32
        };
        let boxed = TextBox {
            x0: grow(x0, -distance, width),
            y0: grow(y0, -distance, height),
            x1: grow(x1, distance, width),
            y1: grow(y1, distance, height),
        };
        if boxed.x1 - boxed.x0 + 1 < MIN_BOX_SIDE || boxed.y1 - boxed.y0 + 1 < MIN_BOX_SIDE {
            continue;
        }
        boxes.push(boxed);
    }
    boxes
}

fn ctc_decode(
    logits: &[f32],
    steps: usize,
    classes: usize,
    characters: &[String],
) -> (String, f32) {
    let mut text = String::new();
    let mut scores = Vec::new();
    let mut previous = 0usize;
    for step in 0..steps {
        let row = &logits[step * classes..(step + 1) * classes];
        let (index, probability) =
            row.iter().enumerate().fold(
                (0, f32::MIN),
                |best, (i, &p)| if p > best.1 { (i, p) } else { best },
            );
        if index != 0 && index != previous {
            if index <= characters.len() {
                text.push_str(&characters[index - 1]);
            } else {
                text.push(' ');
            }
            scores.push(probability);
        }
        previous = index;
    }
    let score = if scores.is_empty() {
        0.0
    } else {
        scores.iter().sum::<f32>() / scores.len() as f32
    };
    (text, score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_become_boxes_grown_by_the_unclip_distance() {
        let (width, height) = (40, 20);
        let mut map = vec![0f32; width * height];
        for y in 5..8 {
            for x in 10..30 {
                map[y * width + x] = 0.9;
            }
        }

        let boxes = boxes_from_probability_map(&map, width, height);

        assert_eq!(
            boxes,
            [TextBox {
                x0: 8,
                y0: 3,
                x1: 31,
                y1: 9
            }]
        );
    }

    #[test]
    fn a_faint_component_is_not_a_box() {
        let mut map = vec![0f32; 40 * 20];
        for x in 10..30 {
            map[6 * 40 + x] = 0.3;
        }

        assert!(boxes_from_probability_map(&map, 40, 20).is_empty());
    }

    #[test]
    fn ctc_collapses_repeats_and_blanks() {
        let characters: Vec<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
        let logits = [
            [0.1, 0.8, 0.1, 0.0],
            [0.1, 0.8, 0.1, 0.0],
            [0.9, 0.05, 0.05, 0.0],
            [0.1, 0.1, 0.8, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.1, 0.8, 0.1, 0.0],
        ]
        .concat();

        let (text, score) = ctc_decode(&logits, 6, 4, &characters);

        assert_eq!(text, "ab a");
        assert!(score > 0.8);
    }

    #[test]
    fn detection_size_is_a_multiple_of_32_under_the_cap() {
        assert_eq!(detection_size(4032, 3024), (1600, 1216));
        assert_eq!(detection_size(473, 473), (480, 480));
    }

    #[test]
    fn the_bundled_dictionary_matches_the_recognizer_it_was_exported_from() {
        assert_eq!(CHARACTERS.len(), 18708);
    }
}
