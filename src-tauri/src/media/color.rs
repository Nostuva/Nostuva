use crate::media::{ColorInfo, ColorPaletteData, Signal, SignalProducer, SignalType};
use image::GenericImageView;

const MODEL_VERSION: &str = "color-kmeans-v1.0";
const NUM_CLUSTERS: usize = 6;
const MAX_ITERATIONS: usize = 20;

pub struct ColorExtractor;

impl ColorExtractor {
    pub fn new() -> Self {
        Self
    }

    /// Extracts a color palette from `image_path`.
    ///
    /// Pass the pre-saved thumbnail path when available to avoid decoding the
    /// full-resolution original. The stored thumbnail is already small enough
    /// that no further downscaling is needed before k-means sampling.
    pub fn extract(&self, image_path: &str) -> Result<ColorPaletteData, String> {
        let img = super::display::open_for_analysis(std::path::Path::new(image_path))
            .map_err(|e| format!("Failed to open image: {}", e))?;

        let rgb_pixels: Vec<[f32; 3]> = img
            .pixels()
            .map(|(_, _, pixel)| [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32])
            .collect();

        if rgb_pixels.is_empty() {
            return Err("No pixels in image".to_string());
        }

        let centroids = kmeans(&rgb_pixels, NUM_CLUSTERS, MAX_ITERATIONS);

        let total = rgb_pixels.len() as f32;
        let mut counts = vec![0usize; centroids.len()];
        for pixel in &rgb_pixels {
            let nearest = nearest_centroid(pixel, &centroids);
            counts[nearest] += 1;
        }

        let mut colors: Vec<ColorInfo> = centroids
            .iter()
            .enumerate()
            .map(|(i, centroid)| {
                let rgb = [
                    centroid[0].round() as u8,
                    centroid[1].round() as u8,
                    centroid[2].round() as u8,
                ];
                let lab = rgb_to_lab(rgb);
                let hex = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                let weight = counts[i] as f32 / total;

                ColorInfo {
                    hex,
                    rgb,
                    lab,
                    weight,
                }
            })
            .collect();

        colors.sort_by(|a, b| {
            b.weight
                .partial_cmp(&a.weight)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        Ok(ColorPaletteData { colors })
    }
}

fn kmeans(data: &[[f32; 3]], k: usize, max_iter: usize) -> Vec<[f32; 3]> {
    let n = data.len();
    if n <= k {
        return data.to_vec();
    }

    let step = n / k;
    let mut centroids: Vec<[f32; 3]> = (0..k).map(|i| data[i * step]).collect();
    let mut assignments = vec![0usize; n];

    for _ in 0..max_iter {
        let mut changed = false;

        for (i, point) in data.iter().enumerate() {
            let nearest = nearest_centroid(point, &centroids);
            if assignments[i] != nearest {
                assignments[i] = nearest;
                changed = true;
            }
        }

        if !changed {
            break;
        }

        let mut sums = vec![[0.0f32; 3]; k];
        let mut counts = vec![0usize; k];

        for (i, point) in data.iter().enumerate() {
            let cluster = assignments[i];
            sums[cluster][0] += point[0];
            sums[cluster][1] += point[1];
            sums[cluster][2] += point[2];
            counts[cluster] += 1;
        }

        for j in 0..k {
            if counts[j] > 0 {
                centroids[j] = [
                    sums[j][0] / counts[j] as f32,
                    sums[j][1] / counts[j] as f32,
                    sums[j][2] / counts[j] as f32,
                ];
            }
        }
    }

    centroids
}

fn nearest_centroid(point: &[f32; 3], centroids: &[[f32; 3]]) -> usize {
    centroids
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = sq_distance(point, a);
            let db = sq_distance(point, b);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn sq_distance(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    let dr = a[0] - b[0];
    let dg = a[1] - b[1];
    let db_val = a[2] - b[2];
    dr * dr + dg * dg + db_val * db_val
}

pub fn rgb_to_lab(rgb: [u8; 3]) -> [f32; 3] {
    let r = pivot_rgb(rgb[0] as f32 / 255.0);
    let g = pivot_rgb(rgb[1] as f32 / 255.0);
    let b = pivot_rgb(rgb[2] as f32 / 255.0);

    // sRGB D65
    let x = r * 0.4124564 + g * 0.3575761 + b * 0.1804375;
    let y = r * 0.2126729 + g * 0.7151522 + b * 0.0721750;
    let z = r * 0.0193339 + g * 0.1191920 + b * 0.9503041;

    let xr = pivot_xyz(x / 0.95047);
    let yr = pivot_xyz(y / 1.00000);
    let zr = pivot_xyz(z / 1.08883);

    let l = 116.0 * yr - 16.0;
    let a = 500.0 * (xr - yr);
    let b_val = 200.0 * (yr - zr);

    [l, a, b_val]
}

pub fn hex_to_rgb(hex: &str) -> Option<[u8; 3]> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

pub fn named_color_to_rgb(name: &str) -> Option<[u8; 3]> {
    match name.to_lowercase().as_str() {
        "red" => Some([255, 0, 0]),
        "green" => Some([0, 128, 0]),
        "blue" => Some([0, 0, 255]),
        "yellow" => Some([255, 255, 0]),
        "orange" => Some([255, 165, 0]),
        "purple" => Some([128, 0, 128]),
        "pink" => Some([255, 192, 203]),
        "cyan" => Some([0, 255, 255]),
        "magenta" => Some([255, 0, 255]),
        "white" => Some([255, 255, 255]),
        "black" => Some([0, 0, 0]),
        "gray" | "grey" => Some([128, 128, 128]),
        "brown" => Some([139, 69, 19]),
        "navy" => Some([0, 0, 128]),
        "teal" => Some([0, 128, 128]),
        "maroon" => Some([128, 0, 0]),
        "olive" => Some([128, 128, 0]),
        "coral" => Some([255, 127, 80]),
        "salmon" => Some([250, 128, 114]),
        "gold" => Some([255, 215, 0]),
        "violet" => Some([238, 130, 238]),
        "indigo" => Some([75, 0, 130]),
        "turquoise" => Some([64, 224, 208]),
        "beige" => Some([245, 245, 220]),
        "ivory" => Some([255, 255, 240]),
        "lavender" => Some([230, 230, 250]),
        "crimson" => Some([220, 20, 60]),
        "khaki" => Some([240, 230, 140]),
        "lime" => Some([0, 255, 0]),
        "aqua" => Some([0, 255, 255]),
        _ => None,
    }
}

pub fn quantize_lab(lab: &[f32; 3]) -> (i32, i32, i32) {
    let l_bin = ((lab[0] / 100.0) * 9.0).round() as i32;
    let a_bin = (((lab[1] + 128.0) / 256.0) * 19.0).round() as i32;
    let b_bin = (((lab[2] + 128.0) / 256.0) * 19.0).round() as i32;

    (l_bin.clamp(0, 9), a_bin.clamp(0, 19), b_bin.clamp(0, 19))
}

#[allow(dead_code)]
pub fn lab_distance(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    (dl * dl + da * da + db * db).sqrt()
}

fn pivot_rgb(v: f32) -> f32 {
    if v > 0.04045 {
        ((v + 0.055) / 1.055).powf(2.4)
    } else {
        v / 12.92
    }
}

fn pivot_xyz(v: f32) -> f32 {
    if v > 0.008856 {
        v.cbrt()
    } else {
        (v * 903.3 + 16.0) / 116.0
    }
}

#[async_trait::async_trait]
impl SignalProducer for ColorExtractor {
    async fn produce(&self, memory_id: &str, file_path: &str) -> Result<Vec<Signal>, String> {
        let file_path_owned = file_path.to_string();
        let palette = tauri::async_runtime::spawn_blocking(move || {
            ColorExtractor::new().extract(&file_path_owned)
        })
        .await
        .map_err(|e| format!("Color extraction task panicked: {}", e))??;

        if palette.colors.is_empty() {
            return Ok(vec![]);
        }

        let data_json = serde_json::to_value(&palette)
            .map_err(|e| format!("Failed to serialize color data: {}", e))?;

        let signal = Signal::new(
            memory_id.to_string(),
            SignalType::ColorPalette,
            self.producer_id().to_string(),
            data_json,
        )
        .with_version(self.version().to_string());

        Ok(vec![signal])
    }

    fn producer_id(&self) -> &str {
        "local:color_kmeans"
    }

    fn version(&self) -> &str {
        MODEL_VERSION
    }

    fn signal_type(&self) -> SignalType {
        SignalType::ColorPalette
    }
}
