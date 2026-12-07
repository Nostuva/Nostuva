use super::{Decoded, Pixels, SourceColour};
use crate::android_jni::{load_app_class, with_env};
use image::RgbImage;
use jni::errors::Error as JniError;
use jni::objects::{JByteBuffer, JString};

pub const WEBVIEW_LACKS_AVIF: bool = false;

const DECODER_CLASS: &str = "com.nostuva.app.DisplayImage";
const HEADER_BYTES: usize = 8;

fn rgb_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<RgbImage, String> {
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 3);
    for pixel in rgba.chunks_exact(4) {
        pixels.extend_from_slice(&pixel[..3]);
    }
    RgbImage::from_raw(width, height, pixels)
        .ok_or_else(|| "ImageDecoder returned a picture of the wrong size".to_string())
}

fn unpack(buffer: &[u8]) -> Result<RgbImage, String> {
    if buffer.len() < HEADER_BYTES {
        return Err("ImageDecoder returned an empty picture".to_string());
    }
    let width = i32::from_ne_bytes(buffer[0..4].try_into().expect("four bytes"));
    let height = i32::from_ne_bytes(buffer[4..8].try_into().expect("four bytes"));
    if width <= 0 || height <= 0 {
        return Err("ImageDecoder returned an empty picture".to_string());
    }
    rgb_from_rgba(width as u32, height as u32, &buffer[HEADER_BYTES..])
}

pub fn decode_container(bytes: &[u8]) -> Result<Decoded, String> {
    let outcome = with_env(
        |env, context| -> Result<Result<RgbImage, String>, JniError> {
            let class = load_app_class(env, context, DECODER_CLASS)?;
            let input = env.byte_array_from_slice(bytes)?;
            let output = env
                .call_static_method(
                    &class,
                    "decode",
                    "([B)Ljava/nio/ByteBuffer;",
                    &[(&input).into()],
                )?
                .l()?;
            if output.is_null() {
                let reason = env
                    .call_static_method(&class, "lastError", "()Ljava/lang/String;", &[])?
                    .l()?;
                let reason = if reason.is_null() {
                    "ImageDecoder could not decode the file".to_string()
                } else {
                    env.get_string(&JString::from(reason))?.into()
                };
                return Ok(Err(reason));
            }
            let buffer = JByteBuffer::from(output);
            let address = env.get_direct_buffer_address(&buffer)?;
            let capacity = env.get_direct_buffer_capacity(&buffer)?;
            let memory = unsafe { std::slice::from_raw_parts(address, capacity) };
            Ok(unpack(memory))
        },
    )?;
    Ok(Decoded {
        pixels: Pixels::Rgb8(outcome?),
        colour: SourceColour::Srgb,
    })
}
