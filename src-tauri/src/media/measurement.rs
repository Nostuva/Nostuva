use crate::media::embeddings::{EmbeddingGemmaEncoder, TextRole};
use crate::media::ocr::{self, ModelFiles};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn status_kib(field: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(field))
                .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
        })
        .unwrap_or(0)
}

fn cpu_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let after_name = stat.rsplit_once(')').map(|(_, rest)| rest).unwrap_or("");
    let fields: Vec<&str> = after_name.split_whitespace().collect();
    let ticks = |index: usize| {
        fields
            .get(index)
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    (ticks(11) + ticks(12)) / 100.0
}

fn load_average() -> f64 {
    std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|text| text.split_whitespace().next()?.parse().ok())
        .unwrap_or(0.0)
}

fn images_in(directory: &Path) -> Vec<PathBuf> {
    let mut images: Vec<PathBuf> = std::fs::read_dir(directory)
        .expect("image directory")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("jpg" | "jpeg" | "png" | "webp")
            )
        })
        .collect();
    images.sort();
    images
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    values[values.len() / 2]
}

#[test]
#[ignore = "needs downloaded models: NOSTUVA_MEASURE_MODELS=<app data>/models NOSTUVA_MEASURE_IMAGES=<dir>"]
fn measure_embedding_and_text_reading_per_image() {
    let models = PathBuf::from(std::env::var("NOSTUVA_MEASURE_MODELS").expect("models directory"));
    let images = images_in(&PathBuf::from(
        std::env::var("NOSTUVA_MEASURE_IMAGES").expect("image directory"),
    ));
    let encoder = EmbeddingGemmaEncoder::new(models.join("embeddinggemma2"));
    let files = ModelFiles::in_directory(&models.join("ppocrv6-small"));
    let rss_before = status_kib("VmRSS:");

    tauri::async_runtime::block_on(async {
        let start = Instant::now();
        encoder
            .encode_text("warm up", TextRole::Query)
            .await
            .expect("text model");
        let text_load = start.elapsed().as_secs_f64();
        let rss_text = status_kib("VmRSS:");

        let start = Instant::now();
        let first = images[0].to_string_lossy().to_string();
        encoder.encode_image(&first).await.expect("first image");
        let vision_first = start.elapsed().as_secs_f64();
        let rss_vision = status_kib("VmRSS:");

        let start = Instant::now();
        let reading = ocr::read_text(files.clone(), &first)
            .await
            .expect("first reading");
        let ocr_first = start.elapsed().as_secs_f64();
        let rss_ocr = status_kib("VmRSS:");
        println!(
            "{}",
            json!({
                "event": "load",
                "text_model_first_query_s": text_load,
                "vision_first_image_s": vision_first,
                "ocr_first_image_s": ocr_first,
                "first_reading_chars": reading.text.chars().count(),
                "rss_mib": {
                    "before": rss_before / 1024,
                    "after_text_model": rss_text / 1024,
                    "after_vision_encoder": rss_vision / 1024,
                    "after_ocr": rss_ocr / 1024,
                    "peak": status_kib("VmHWM:") / 1024
                },
                "cores": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
            })
        );

        let (mut embed_wall, mut embed_cpu, mut ocr_wall, mut ocr_cpu) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut loads = Vec::new();
        for image in &images {
            let path = image.to_string_lossy().to_string();
            let (wall, cpu) = (Instant::now(), cpu_seconds());
            encoder.encode_image(&path).await.expect("embedding");
            embed_wall.push(wall.elapsed().as_secs_f64());
            embed_cpu.push(cpu_seconds() - cpu);
            let (wall, cpu) = (Instant::now(), cpu_seconds());
            ocr::read_text(files.clone(), &path).await.expect("reading");
            ocr_wall.push(wall.elapsed().as_secs_f64());
            ocr_cpu.push(cpu_seconds() - cpu);
            loads.push(load_average());
        }
        let (mut query_wall, mut query_cpu) = (Vec::new(), Vec::new());
        for query in ["a red bicycle leaning on a wall", "Drachen in Sturmwolken"] {
            for _ in 0..5 {
                let (wall, cpu) = (Instant::now(), cpu_seconds());
                encoder
                    .encode_text(query, TextRole::Query)
                    .await
                    .expect("query");
                query_wall.push(wall.elapsed().as_secs_f64());
                query_cpu.push(cpu_seconds() - cpu);
            }
        }
        let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
        println!(
            "{}",
            json!({
                "event": "per_image",
                "images": images.len(),
                "embedding_wall_s": {"p50": median(&mut embed_wall.clone()), "mean": mean(&embed_wall), "max": embed_wall.iter().cloned().fold(0.0, f64::max)},
                "embedding_cpu_s": {"p50": median(&mut embed_cpu.clone()), "mean": mean(&embed_cpu)},
                "ocr_wall_s": {"p50": median(&mut ocr_wall.clone()), "mean": mean(&ocr_wall), "max": ocr_wall.iter().cloned().fold(0.0, f64::max)},
                "ocr_cpu_s": {"p50": median(&mut ocr_cpu.clone()), "mean": mean(&ocr_cpu)},
                "query_wall_ms": {"p50": median(&mut query_wall.clone()) * 1000.0},
                "query_cpu_ms": {"p50": median(&mut query_cpu.clone()) * 1000.0},
                "load_average_1min": {"min": loads.iter().cloned().fold(f64::MAX, f64::min), "max": loads.iter().cloned().fold(0.0, f64::max)},
                "rss_peak_mib": status_kib("VmHWM:") / 1024,
                "rss_now_mib": status_kib("VmRSS:") / 1024,
            })
        );
    });
}
