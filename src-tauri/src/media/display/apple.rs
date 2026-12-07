use super::{colour, Decoded, Pixels, SourceColour};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

pub const WEBVIEW_LACKS_AVIF: bool = false;

type CfRef = *const c_void;

const ALPHA_NONE_SKIP_LAST: u32 = 5;
const FLOAT_COMPONENTS: u32 = 1 << 8;
const BYTE_ORDER_32_LITTLE: u32 = 2 << 12;
const BITMAP_INFO_FLOAT_RGBX: u32 = ALPHA_NONE_SKIP_LAST | FLOAT_COMPONENTS | BYTE_ORDER_32_LITTLE;
const CHANNELS: usize = 4;
const BITS_PER_COMPONENT: usize = 32;

#[repr(C)]
struct CgPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
struct CgSize {
    width: f64,
    height: f64,
}

#[repr(C)]
struct CgRect {
    origin: CgPoint,
    size: CgSize,
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: CfRef;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFDataCreate(allocator: CfRef, bytes: *const u8, length: isize) -> CfRef;
    fn CFDictionaryCreate(
        allocator: CfRef,
        keys: *const CfRef,
        values: *const CfRef,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CfRef;
    fn CFRelease(value: CfRef);
}

#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: CfRef;
    static kCGImageSourceCreateThumbnailWithTransform: CfRef;
    static kCGImageSourceShouldCacheImmediately: CfRef;
    fn CGImageSourceCreateWithData(data: CfRef, options: CfRef) -> CfRef;
    fn CGImageSourceCreateThumbnailAtIndex(source: CfRef, index: usize, options: CfRef) -> CfRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    static kCGColorSpaceExtendedLinearSRGB: CfRef;
    fn CGColorSpaceCreateWithName(name: CfRef) -> CfRef;
    fn CGImageGetWidth(image: CfRef) -> usize;
    fn CGImageGetHeight(image: CfRef) -> usize;
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: CfRef,
        bitmap_info: u32,
    ) -> CfRef;
    fn CGContextDrawImage(context: CfRef, rect: CgRect, image: CfRef);
}

struct Owned(CfRef);

impl Owned {
    fn new(value: CfRef, what: &str) -> Result<Self, String> {
        if value.is_null() {
            Err(format!("ImageIO could not create {what}"))
        } else {
            Ok(Self(value))
        }
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

fn decode_options() -> Result<Owned, String> {
    let keys = unsafe {
        [
            kCGImageSourceCreateThumbnailFromImageAlways,
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceShouldCacheImmediately,
        ]
    };
    let values = unsafe { [kCFBooleanTrue; 3] };
    let options = unsafe {
        CFDictionaryCreate(
            ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            keys.len() as isize,
            ptr::addr_of!(kCFTypeDictionaryKeyCallBacks),
            ptr::addr_of!(kCFTypeDictionaryValueCallBacks),
        )
    };
    Owned::new(options, "the decode options")
}

pub fn decode_container(bytes: &[u8]) -> Result<Decoded, String> {
    let data = Owned::new(
        unsafe { CFDataCreate(ptr::null(), bytes.as_ptr(), bytes.len() as isize) },
        "a data object",
    )?;
    let source = Owned::new(
        unsafe { CGImageSourceCreateWithData(data.0, ptr::null()) },
        "an image source (ImageIO does not recognise the file)",
    )?;
    let options = decode_options()?;
    let picture = Owned::new(
        unsafe { CGImageSourceCreateThumbnailAtIndex(source.0, 0, options.0) },
        "a picture (ImageIO could not decode the file)",
    )?;

    let width = unsafe { CGImageGetWidth(picture.0) };
    let height = unsafe { CGImageGetHeight(picture.0) };
    if width == 0 || height == 0 {
        return Err("ImageIO returned an empty picture".to_string());
    }
    let space = Owned::new(
        unsafe { CGColorSpaceCreateWithName(kCGColorSpaceExtendedLinearSRGB) },
        "the extended linear sRGB colour space",
    )?;
    let mut canvas = vec![0f32; width * height * CHANNELS];
    let context = Owned::new(
        unsafe {
            CGBitmapContextCreate(
                canvas.as_mut_ptr().cast(),
                width,
                height,
                BITS_PER_COMPONENT,
                width * CHANNELS * size_of::<f32>(),
                space.0,
                BITMAP_INFO_FLOAT_RGBX,
            )
        },
        "a bitmap context",
    )?;
    unsafe {
        CGContextDrawImage(
            context.0,
            CgRect {
                origin: CgPoint { x: 0.0, y: 0.0 },
                size: CgSize {
                    width: width as f64,
                    height: height as f64,
                },
            },
            picture.0,
        )
    };
    drop(context);

    let image = colour::tone_map_linear_srgb(&canvas, CHANNELS, width as u32, height as u32);
    Ok(Decoded {
        pixels: Pixels::Rgb8(image),
        colour: SourceColour::Srgb,
    })
}
