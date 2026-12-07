use super::Pixels;
use image::{ImageBuffer, Rgb, RgbImage};
use moxcms::{
    CicpColorPrimaries, ColorProfile, DataColorSpace, Layout, MatrixCoefficients,
    TransferCharacteristics, TransformOptions,
};

const CICP_BT709_PRIMARIES: u8 = 1;
const CICP_UNSPECIFIED: u8 = 2;
const CICP_TRANSFER_BT709: u8 = 1;
const CICP_TRANSFER_SRGB: u8 = 13;
const TRANSFER_PQ: u8 = 16;
const PRIMARIES_DISPLAY_P3: u8 = 12;
const REFERENCE_WHITE_NITS: f64 = 203.0;
const SRGB_TABLE_SIZE: usize = 8192;
const HIGHLIGHT_KNEE: f32 = 0.75;
const SDR_PEAK_LUMINANCE: f32 = 1.01;
const LUMA_SRGB: [f32; 3] = [0.2126, 0.7152, 0.0722];
const BT2020_TO_SRGB: [[f32; 3]; 3] = [
    [1.6605, -0.5876, -0.0728],
    [-0.1246, 1.1329, -0.0083],
    [-0.0182, -0.1006, 1.1187],
];
const DISPLAY_P3_TO_SRGB: [[f32; 3]; 3] = [
    [1.2249, -0.2247, 0.0],
    [-0.0420, 1.0419, 0.0],
    [-0.0197, -0.0786, 1.0979],
];

#[derive(Clone, Debug, PartialEq)]
pub enum SourceColour {
    Srgb,
    Icc(Vec<u8>),
    Cicp {
        primaries: u8,
        transfer: u8,
        matrix: u8,
        full_range: bool,
    },
}

fn is_plain_srgb(primaries: u8, transfer: u8) -> bool {
    matches!(primaries, CICP_BT709_PRIMARIES | CICP_UNSPECIFIED)
        && matches!(
            transfer,
            CICP_TRANSFER_BT709 | CICP_TRANSFER_SRGB | CICP_UNSPECIFIED
        )
}

fn source_profile(colour: &SourceColour) -> Result<Option<ColorProfile>, String> {
    match colour {
        SourceColour::Srgb => Ok(None),
        SourceColour::Icc(icc) => {
            let profile = ColorProfile::new_from_slice(icc)
                .map_err(|e| format!("Unreadable colour profile: {e}"))?;
            Ok((profile.color_space == DataColorSpace::Rgb).then_some(profile))
        }
        SourceColour::Cicp {
            primaries,
            transfer,
            matrix,
            full_range,
        } => {
            if is_plain_srgb(*primaries, *transfer) {
                return Ok(None);
            }
            let cicp = moxcms::CicpProfile {
                color_primaries: CicpColorPrimaries::try_from(*primaries)
                    .map_err(|_| format!("Unknown colour primaries {primaries}"))?,
                transfer_characteristics: TransferCharacteristics::try_from(*transfer)
                    .map_err(|_| format!("Unknown transfer characteristics {transfer}"))?,
                matrix_coefficients: MatrixCoefficients::try_from(*matrix)
                    .unwrap_or(MatrixCoefficients::Bt709),
                full_range: *full_range,
            };
            Ok(Some(ColorProfile::new_from_cicp(cicp)))
        }
    }
}

pub fn into_srgb(pixels: Pixels, colour: &SourceColour) -> Result<RgbImage, String> {
    match pixels {
        Pixels::Rgb8(mut image) => {
            convert_8bit(&mut image, colour);
            Ok(image)
        }
        Pixels::Rgb16(image) => Ok(convert_16bit(image, colour)),
    }
}

fn load_source(colour: &SourceColour) -> Option<ColorProfile> {
    match source_profile(colour) {
        Ok(source) => source,
        Err(error) => {
            log::warn!("{error}; treating the pixels as sRGB");
            None
        }
    }
}

fn convert_8bit(image: &mut RgbImage, colour: &SourceColour) {
    let Some(source) = load_source(colour) else {
        return;
    };
    let transform = match source.create_transform_8bit(
        Layout::Rgb,
        &ColorProfile::new_srgb(),
        Layout::Rgb,
        TransformOptions::default(),
    ) {
        Ok(transform) => transform,
        Err(error) => {
            log::warn!("Colour conversion unavailable: {error}");
            return;
        }
    };
    let source_pixels = image.as_raw().clone();
    let destination: &mut [u8] = &mut *image;
    if let Err(error) = transform.transform(&source_pixels, destination) {
        log::warn!("Colour conversion failed: {error}");
    }
}

fn quantize(value: u16) -> u8 {
    ((value as u32 + 128) / 257) as u8
}

fn convert_16bit(image: ImageBuffer<Rgb<u16>, Vec<u16>>, colour: &SourceColour) -> RgbImage {
    let (width, height) = image.dimensions();
    let mut samples = image.into_raw();
    if let SourceColour::Cicp {
        primaries,
        transfer: TRANSFER_PQ,
        ..
    } = colour
    {
        return tone_map_pq(&samples, width, height, *primaries);
    }
    if let Some(source) = load_source(colour) {
        let transformed = source
            .create_transform_16bit(
                Layout::Rgb,
                &ColorProfile::new_srgb(),
                Layout::Rgb,
                TransformOptions::default(),
            )
            .and_then(|transform| {
                let mut converted = vec![0u16; samples.len()];
                transform.transform(&samples, &mut converted)?;
                Ok(converted)
            });
        match transformed {
            Ok(converted) => samples = converted,
            Err(error) => log::warn!("Colour conversion failed: {error}"),
        }
    }
    let pixels = samples.into_iter().map(quantize).collect();
    RgbImage::from_raw(width, height, pixels).expect("sample count matches the dimensions")
}

fn pq_to_linear_table() -> Vec<f32> {
    const M1: f64 = 2610.0 / 16384.0;
    const M2: f64 = 2523.0 / 4096.0 * 128.0;
    const C1: f64 = 3424.0 / 4096.0;
    const C2: f64 = 2413.0 / 4096.0 * 32.0;
    const C3: f64 = 2392.0 / 4096.0 * 32.0;
    (0..=u16::MAX)
        .map(|code| {
            let power = (code as f64 / 65535.0).powf(1.0 / M2);
            let nits = 10000.0 * ((power - C1).max(0.0) / (C2 - C3 * power)).powf(1.0 / M1);
            (nits / REFERENCE_WHITE_NITS) as f32
        })
        .collect()
}

fn srgb_encode_table() -> Vec<u8> {
    (0..SRGB_TABLE_SIZE)
        .map(|index| {
            let linear = index as f64 / (SRGB_TABLE_SIZE - 1) as f64;
            let encoded = if linear <= 0.0031308 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            (encoded * 255.0 + 0.5) as u8
        })
        .collect()
}

fn soften_highlights(luminance: f32) -> f32 {
    if luminance <= HIGHLIGHT_KNEE {
        return luminance;
    }
    let room = 1.0 - HIGHLIGHT_KNEE;
    let excess = luminance - HIGHLIGHT_KNEE;
    HIGHLIGHT_KNEE + room * excess / (excess + room)
}

fn luminance(linear: [f32; 3]) -> f32 {
    LUMA_SRGB[0] * linear[0] + LUMA_SRGB[1] * linear[1] + LUMA_SRGB[2] * linear[2]
}

fn tone_map_linear(width: u32, height: u32, linear_at: impl Fn(usize) -> [f32; 3]) -> RgbImage {
    let count = width as usize * height as usize;
    let encode = srgb_encode_table();
    let top = (SRGB_TABLE_SIZE - 1) as f32;
    let has_highlights = (0..count).any(|index| luminance(linear_at(index)) > SDR_PEAK_LUMINANCE);
    let mut pixels = Vec::with_capacity(count * 3);
    for index in 0..count {
        let linear = linear_at(index);
        let before = luminance(linear);
        let scale = if has_highlights && before > 0.0 {
            soften_highlights(before) / before
        } else {
            1.0
        };
        for channel in linear {
            let value = (channel * scale).clamp(0.0, 1.0);
            pixels.push(encode[(value * top + 0.5) as usize]);
        }
    }
    RgbImage::from_raw(width, height, pixels).expect("sample count matches the dimensions")
}

#[cfg_attr(not(any(target_os = "macos", target_os = "ios")), allow(dead_code))]
pub(super) fn tone_map_linear_srgb(
    samples: &[f32],
    channels: usize,
    width: u32,
    height: u32,
) -> RgbImage {
    tone_map_linear(width, height, |index| {
        let base = index * channels;
        [samples[base], samples[base + 1], samples[base + 2]]
    })
}

fn tone_map_pq(samples: &[u16], width: u32, height: u32, primaries: u8) -> RgbImage {
    let to_srgb = if primaries == PRIMARIES_DISPLAY_P3 {
        DISPLAY_P3_TO_SRGB
    } else {
        BT2020_TO_SRGB
    };
    let decode = pq_to_linear_table();
    tone_map_linear(width, height, |index| {
        let base = index * 3;
        let linear = [
            decode[samples[base] as usize],
            decode[samples[base + 1] as usize],
            decode[samples[base + 2] as usize],
        ];
        to_srgb.map(|row| row[0] * linear[0] + row[1] * linear[1] + row[2] * linear[2])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn pixel(colour: &SourceColour, rgb: [u8; 3]) -> [u8; 3] {
        let image = RgbImage::from_pixel(4, 4, Rgb(rgb));
        into_srgb(Pixels::Rgb8(image), colour)
            .unwrap()
            .get_pixel(0, 0)
            .0
    }

    fn pq_code(nits: f64) -> u16 {
        const M1: f64 = 2610.0 / 16384.0;
        const M2: f64 = 2523.0 / 4096.0 * 128.0;
        const C1: f64 = 3424.0 / 4096.0;
        const C2: f64 = 2413.0 / 4096.0 * 32.0;
        const C3: f64 = 2392.0 / 4096.0 * 32.0;
        let power = (nits / 10000.0).powf(M1);
        (((C1 + C2 * power) / (1.0 + C3 * power)).powf(M2) * 65535.0).round() as u16
    }

    fn pq_pixel(nits: [f64; 3]) -> [u8; 3] {
        let samples = nits.map(pq_code);
        let image = ImageBuffer::from_raw(1, 1, samples.to_vec()).unwrap();
        let pq = SourceColour::Cicp {
            primaries: 9,
            transfer: 16,
            matrix: 9,
            full_range: true,
        };
        into_srgb(Pixels::Rgb16(image), &pq)
            .unwrap()
            .get_pixel(0, 0)
            .0
    }

    #[test]
    fn pq_diffuse_white_lands_near_white_and_highlights_do_not_clip_colour() {
        let [red, green, blue] = pq_pixel([203.0, 203.0, 203.0]);
        assert!(red >= 225 && red.abs_diff(green) <= 2 && red.abs_diff(blue) <= 2);
        let [red, green, blue] = pq_pixel([1000.0, 1000.0, 1000.0]);
        assert!(red >= 240 && red.abs_diff(blue) <= 2 && green >= 240);
        let [red, green, blue] = pq_pixel([4.0, 4.0, 4.0]);
        assert!(red < 60 && red.abs_diff(green) <= 2 && red.abs_diff(blue) <= 2);
        let [red, green, blue] = pq_pixel([160.0, 10.0, 10.0]);
        assert!(red > 190 && green < 90 && blue < 90, "{red} {green} {blue}");
    }

    fn extended_pixel(linear: [f32; 3]) -> [u8; 3] {
        let peak = [4.9206; 3];
        let samples = [linear, peak].concat();
        tone_map_linear_srgb(&samples, 3, 2, 1).get_pixel(0, 0).0
    }

    fn sdr_pixel(linear: [f32; 3]) -> [u8; 3] {
        tone_map_linear_srgb(&linear, 3, 1, 1).get_pixel(0, 0).0
    }

    #[test]
    fn extended_linear_diffuse_white_stays_white_beside_a_highlight() {
        let [red, green, blue] = extended_pixel([0.99965; 3]);
        assert!(
            red > 235 && green > 235 && blue > 235,
            "{red} {green} {blue}"
        );
        assert!(red.abs_diff(green) <= 1 && red.abs_diff(blue) <= 1);
    }

    #[test]
    fn extended_linear_highlight_reaches_the_top_without_a_colour_shift() {
        let [red, green, blue] = sdr_pixel([4.9206; 3]);
        assert!(
            red >= 250 && red == green && red == blue,
            "{red} {green} {blue}"
        );
        let [red, green, blue] = sdr_pixel([4.9206, 4.9206, 4.9206 * 0.9]);
        assert!(
            red >= 250 && red == green && blue >= 240,
            "{red} {green} {blue}"
        );
    }

    #[test]
    fn extended_linear_red_with_negative_channels_stays_saturated() {
        let [red, green, blue] = extended_pixel([1.2914, -0.0430, 0.0359]);
        assert!(red > 200 && green < 60 && blue < 60, "{red} {green} {blue}");
    }

    #[test]
    fn extended_linear_bt2020_green_with_a_negative_red_stays_green() {
        let [red, green, blue] = extended_pixel([-0.3335, 0.7840, 0.0413]);
        assert!(green > 200 && red < 60 && blue < 80, "{red} {green} {blue}");
    }

    #[test]
    fn extended_linear_blue_stays_blue() {
        let [red, green, blue] = extended_pixel([-0.0352, 0.1022, 0.8896]);
        assert!(
            blue > 200 && red < 60 && green < 120,
            "{red} {green} {blue}"
        );
    }

    #[test]
    fn an_sdr_range_image_is_encoded_without_a_knee() {
        assert_eq!(sdr_pixel([1.0; 3]), [255, 255, 255]);
        assert_eq!(sdr_pixel([0.0; 3]), [0, 0, 0]);
        let [red, green, blue] = sdr_pixel([0.2159, 0.2159, 0.2159]);
        assert_eq!((red, green, blue), (128, 128, 128));
        let [red, green, blue] = sdr_pixel([1.0, 0.9, -0.1]);
        assert_eq!((red, green, blue), (255, 243, 0));
    }

    #[test]
    fn srgb_and_unspecified_sources_are_left_alone() {
        assert_eq!(pixel(&SourceColour::Srgb, [10, 200, 90]), [10, 200, 90]);
        let plain = SourceColour::Cicp {
            primaries: 1,
            transfer: 13,
            matrix: 6,
            full_range: true,
        };
        assert_eq!(pixel(&plain, [10, 200, 90]), [10, 200, 90]);
    }

    #[test]
    fn display_p3_green_lands_inside_the_srgb_gamut() {
        let p3 = SourceColour::Cicp {
            primaries: 12,
            transfer: 13,
            matrix: 6,
            full_range: true,
        };
        let [red, green, blue] = pixel(&p3, [0, 255, 0]);
        assert_eq!((red, green, blue), (0, 255, 0));
        let [red, green, _] = pixel(&p3, [128, 128, 128]);
        assert!(red.abs_diff(green) <= 1);
        let [red, green, blue] = pixel(&p3, [200, 100, 50]);
        assert!(
            red > 200 && green < 100 && blue < 50,
            "{red} {green} {blue}"
        );
    }

    #[test]
    fn an_unreadable_profile_leaves_the_pixels_alone() {
        assert_eq!(
            pixel(&SourceColour::Icc(vec![0; 16]), [10, 200, 90]),
            [10, 200, 90]
        );
    }
}
