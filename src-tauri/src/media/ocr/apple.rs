use super::{ModelFiles, RecognizedLine};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{sel, AnyThread};
use objc2_core_foundation::CFData;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
};
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequestTextRecognitionLevel};

pub const REQUIRES_MODEL_FILES: bool = false;
pub const PRODUCER: &str = "apple:vision";
pub const MODEL_VERSION: &str = "vision-accurate-1";

const BITS_PER_COMPONENT: usize = 8;
const BITS_PER_PIXEL: usize = 32;
const BYTES_PER_PIXEL: usize = 4;

pub fn recognize_lines(
    image: &image::DynamicImage,
    _models: &ModelFiles,
) -> Result<Vec<RecognizedLine>, String> {
    autoreleasepool(|_| recognize_image(image))
}

fn recognize_image(image: &image::DynamicImage) -> Result<Vec<RecognizedLine>, String> {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return Ok(Vec::new());
    }
    let cg_image = cg_image_of(image)?;
    let request = text_request();
    let handler = unsafe {
        VNImageRequestHandler::initWithCGImage_options(
            VNImageRequestHandler::alloc(),
            &cg_image,
            &NSDictionary::<_, AnyObject>::new(),
        )
    };
    let requests = NSArray::from_retained_slice(&[Retained::into_super(Retained::into_super(
        request.clone(),
    ))]);
    handler
        .performRequests_error(&requests)
        .map_err(|e| format!("Vision text request failed: {}", e.localizedDescription()))?;

    let observations = request.results().unwrap_or_default();
    Ok(observations
        .iter()
        .filter_map(|observation| {
            let candidate = observation.topCandidates(1).firstObject()?;
            let text = candidate.string().to_string();
            if text.trim().is_empty() {
                return None;
            }
            let rect = unsafe { observation.boundingBox() };
            let (w, h) = (width as f64, height as f64);
            Some(RecognizedLine {
                bounds: [
                    (rect.origin.x * w) as f32,
                    ((1.0 - rect.origin.y - rect.size.height) * h) as f32,
                    ((rect.origin.x + rect.size.width) * w) as f32,
                    ((1.0 - rect.origin.y) * h) as f32,
                ],
                text,
                confidence: candidate.confidence().clamp(0.0, 1.0),
            })
        })
        .collect())
}

fn text_request() -> Retained<VNRecognizeTextRequest> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    request.setUsesLanguageCorrection(true);
    if request.respondsToSelector(sel!(setAutomaticallyDetectsLanguage:)) {
        request.setAutomaticallyDetectsLanguage(true);
    }
    request
}

fn cg_image_of(
    image: &image::DynamicImage,
) -> Result<objc2_core_foundation::CFRetained<CGImage>, String> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let opaque = flatten_onto_white(image.to_rgba8().into_raw());
    let data = CFData::from_bytes(&opaque);
    let provider =
        CGDataProvider::with_cf_data(Some(&data)).ok_or("Vision input: no data provider")?;
    let colour_space = CGColorSpace::new_device_rgb().ok_or("Vision input: no colour space")?;
    unsafe {
        CGImage::new(
            width,
            height,
            BITS_PER_COMPONENT,
            BITS_PER_PIXEL,
            width * BYTES_PER_PIXEL,
            Some(&colour_space),
            CGBitmapInfo(CGImageAlphaInfo::NoneSkipLast.0),
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
    .ok_or_else(|| "Vision input: the image could not be wrapped".to_string())
}

fn flatten_onto_white(mut rgba: Vec<u8>) -> Vec<u8> {
    for pixel in rgba.chunks_exact_mut(BYTES_PER_PIXEL) {
        let alpha = pixel[3] as u32;
        if alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * alpha + 255 * (255 - alpha)) / 255) as u8;
            }
            pixel[3] = 255;
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_accurate_reading_with_language_correction_and_detection() {
        autoreleasepool(|_| {
            let request = text_request();
            assert_eq!(
                request.recognitionLevel(),
                VNRequestTextRecognitionLevel::Accurate
            );
            assert!(request.usesLanguageCorrection());
            if request.respondsToSelector(sel!(automaticallyDetectsLanguage)) {
                assert!(request.automaticallyDetectsLanguage());
            }
        });
    }

    #[test]
    fn empty_and_blank_images_return_no_lines_without_models() {
        let models = ModelFiles::in_directory(std::path::Path::new("/nonexistent"));
        for image in [
            image::DynamicImage::new_rgb8(0, 0),
            image::DynamicImage::new_rgb8(320, 240),
        ] {
            assert!(recognize_lines(&image, &models).unwrap().is_empty());
        }
    }

    #[test]
    fn transparent_pixels_become_white_and_opaque_pixels_stay() {
        let flattened = flatten_onto_white(vec![0, 0, 0, 0, 10, 20, 30, 255, 0, 0, 0, 128]);

        assert_eq!(&flattened[0..4], [255, 255, 255, 255]);
        assert_eq!(&flattened[4..8], [10, 20, 30, 255]);
        assert_eq!(&flattened[8..12], [127, 127, 127, 255]);
    }

    #[test]
    #[ignore = "needs images: NOSTUVA_MEASURE_IMAGES=<dir>"]
    fn vision_reading_time_and_text_per_image() {
        let directory = std::env::var("NOSTUVA_MEASURE_IMAGES").expect("image directory");
        let models = ModelFiles::in_directory(std::path::Path::new("/nonexistent"));
        let mut paths: Vec<_> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        paths.sort();
        for path in paths {
            let image = crate::media::display::open_for_analysis(&path).unwrap();
            let start = std::time::Instant::now();
            let lines = recognize_lines(&image, &models).unwrap();
            let seconds = start.elapsed().as_secs_f64();
            let text: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
            println!(
                "{} {}x{} {:.2}s {} lines: {}",
                path.file_name().unwrap().to_string_lossy(),
                image.width(),
                image.height(),
                seconds,
                lines.len(),
                text.join(" | ")
            );
        }
    }

    #[test]
    fn vision_reads_a_screenshot_with_boxes_inside_the_image() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/ocr/screen-invoice.png");
        let image = image::open(path).unwrap();
        let models = ModelFiles::in_directory(std::path::Path::new("/nonexistent"));

        let lines = recognize_lines(&image, &models).unwrap();

        assert!(lines.iter().any(|line| line.text.contains("INV-3675")));
        let heading = lines
            .iter()
            .find(|line| line.text.contains("Personal workspace"))
            .unwrap();
        assert!(heading.bounds[1] < image.height() as f32 / 4.0);
        for line in &lines {
            let [x0, y0, x1, y1] = line.bounds;
            assert!(0.0 <= x0 && x0 < x1 && x1 <= image.width() as f32 + 1.0);
            assert!(0.0 <= y0 && y0 < y1 && y1 <= image.height() as f32 + 1.0);
            assert!((0.0..=1.0).contains(&line.confidence));
        }
    }
}
