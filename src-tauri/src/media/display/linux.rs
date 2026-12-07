use super::colour::SourceColour;
use super::{Decoded, Pixels};
use image::{ImageBuffer, RgbImage};
use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::OnceLock;

pub const WEBVIEW_LACKS_AVIF: bool = true;

const LIBRARY_NAMES: [&str; 2] = ["libheif.so.1", "libheif.so"];
const COLORSPACE_RGB: c_int = 1;
const CHROMA_INTERLEAVED_RGB: c_int = 10;
const CHROMA_INTERLEAVED_RRGGBB_LE: c_int = 14;
const CHANNEL_INTERLEAVED: c_int = 10;
const PROFILE_NCLX: u32 = u32::from_be_bytes(*b"nclx");
const PROFILE_PROF: u32 = u32::from_be_bytes(*b"prof");
const PROFILE_RICC: u32 = u32::from_be_bytes(*b"rICC");
const ERROR_OK: c_int = 0;

#[repr(C)]
struct HeifError {
    code: c_int,
    subcode: c_int,
    message: *const c_char,
}

#[repr(C)]
struct Nclx {
    version: u8,
    primaries: c_int,
    transfer: c_int,
    matrix: c_int,
    full_range: u8,
}

type Context = *mut c_void;
type Handle = *mut c_void;
type Picture = *mut c_void;

struct LibHeif {
    _library: Library,
    context_alloc: unsafe extern "C" fn() -> Context,
    context_free: unsafe extern "C" fn(Context),
    read_from_memory:
        unsafe extern "C" fn(Context, *const c_void, usize, *const c_void) -> HeifError,
    primary_handle: unsafe extern "C" fn(Context, *mut Handle) -> HeifError,
    handle_release: unsafe extern "C" fn(Handle),
    handle_luma_bits: unsafe extern "C" fn(Handle) -> c_int,
    profile_type: unsafe extern "C" fn(Handle) -> u32,
    profile_size: unsafe extern "C" fn(Handle) -> usize,
    profile_data: unsafe extern "C" fn(Handle, *mut c_void) -> HeifError,
    nclx_profile: unsafe extern "C" fn(Handle, *mut *mut Nclx) -> HeifError,
    nclx_free: unsafe extern "C" fn(*mut Nclx),
    decode_image:
        unsafe extern "C" fn(Handle, *mut Picture, c_int, c_int, *const c_void) -> HeifError,
    image_release: unsafe extern "C" fn(Picture),
    image_width: unsafe extern "C" fn(Picture, c_int) -> c_int,
    image_height: unsafe extern "C" fn(Picture, c_int) -> c_int,
    image_plane: unsafe extern "C" fn(Picture, c_int, *mut c_int) -> *const u8,
    image_bit_range: unsafe extern "C" fn(Picture, c_int) -> c_int,
}

unsafe fn symbol<T: Copy>(library: &Library, name: &str) -> Result<T, String> {
    library
        .get::<T>(name.as_bytes())
        .map(|found| *found)
        .map_err(|e| format!("libheif is missing {name}: {e}"))
}

impl LibHeif {
    fn open() -> Result<Self, String> {
        let library = LIBRARY_NAMES
            .iter()
            .find_map(|name| unsafe { Library::new(*name).ok() })
            .ok_or_else(|| {
                "libheif is not installed (install libheif1 and libheif-plugin-libde265)"
                    .to_string()
            })?;
        unsafe {
            Ok(Self {
                context_alloc: symbol(&library, "heif_context_alloc")?,
                context_free: symbol(&library, "heif_context_free")?,
                read_from_memory: symbol(&library, "heif_context_read_from_memory_without_copy")?,
                primary_handle: symbol(&library, "heif_context_get_primary_image_handle")?,
                handle_release: symbol(&library, "heif_image_handle_release")?,
                handle_luma_bits: symbol(&library, "heif_image_handle_get_luma_bits_per_pixel")?,
                profile_type: symbol(&library, "heif_image_handle_get_color_profile_type")?,
                profile_size: symbol(&library, "heif_image_handle_get_raw_color_profile_size")?,
                profile_data: symbol(&library, "heif_image_handle_get_raw_color_profile")?,
                nclx_profile: symbol(&library, "heif_image_handle_get_nclx_color_profile")?,
                nclx_free: symbol(&library, "heif_nclx_color_profile_free")?,
                decode_image: symbol(&library, "heif_decode_image")?,
                image_release: symbol(&library, "heif_image_release")?,
                image_width: symbol(&library, "heif_image_get_width")?,
                image_height: symbol(&library, "heif_image_get_height")?,
                image_plane: symbol(&library, "heif_image_get_plane_readonly")?,
                image_bit_range: symbol(&library, "heif_image_get_bits_per_pixel_range")?,
                _library: library,
            })
        }
    }
}

fn library() -> Result<&'static LibHeif, String> {
    static LIBRARY: OnceLock<Result<LibHeif, String>> = OnceLock::new();
    LIBRARY
        .get_or_init(LibHeif::open)
        .as_ref()
        .map_err(Clone::clone)
}

fn check(error: HeifError, step: &str) -> Result<(), String> {
    if error.code == ERROR_OK {
        return Ok(());
    }
    let message = if error.message.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(error.message) }
            .to_string_lossy()
            .into_owned()
    };
    Err(format!(
        "libheif {step} failed ({}/{}): {message}",
        error.code, error.subcode
    ))
}

struct ContextGuard<'a>(&'a LibHeif, Context);
struct HandleGuard<'a>(&'a LibHeif, Handle);
struct PictureGuard<'a>(&'a LibHeif, Picture);

impl Drop for ContextGuard<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.context_free)(self.1) }
    }
}

impl Drop for HandleGuard<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.handle_release)(self.1) }
    }
}

impl Drop for PictureGuard<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.image_release)(self.1) }
    }
}

fn source_colour(lib: &LibHeif, handle: &HandleGuard) -> Result<SourceColour, String> {
    match unsafe { (lib.profile_type)(handle.1) } {
        PROFILE_PROF | PROFILE_RICC => {
            let size = unsafe { (lib.profile_size)(handle.1) };
            let mut icc = vec![0u8; size];
            check(
                unsafe { (lib.profile_data)(handle.1, icc.as_mut_ptr().cast()) },
                "colour profile read",
            )?;
            Ok(SourceColour::Icc(icc))
        }
        PROFILE_NCLX => {
            let mut nclx: *mut Nclx = std::ptr::null_mut();
            check(
                unsafe { (lib.nclx_profile)(handle.1, &mut nclx) },
                "nclx profile read",
            )?;
            if nclx.is_null() {
                return Ok(SourceColour::Srgb);
            }
            let colour = unsafe {
                SourceColour::Cicp {
                    primaries: (*nclx).primaries as u8,
                    transfer: (*nclx).transfer as u8,
                    matrix: (*nclx).matrix as u8,
                    full_range: (*nclx).full_range != 0,
                }
            };
            unsafe { (lib.nclx_free)(nclx) };
            Ok(colour)
        }
        _ => Ok(SourceColour::Srgb),
    }
}

fn rows(plane: *const u8, stride: usize, height: usize) -> impl Iterator<Item = &'static [u8]> {
    (0..height)
        .map(move |row| unsafe { std::slice::from_raw_parts(plane.add(row * stride), stride) })
}

fn shallow_pixels(plane: *const u8, stride: usize, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width * height * 3);
    for line in rows(plane, stride, height) {
        pixels.extend_from_slice(&line[..width * 3]);
    }
    pixels
}

fn deep_samples(
    plane: *const u8,
    stride: usize,
    width: usize,
    height: usize,
    bit_range: c_int,
) -> Vec<u16> {
    let maximum = ((1u32 << bit_range.clamp(9, 16)) - 1).max(1);
    let mut samples = Vec::with_capacity(width * height * 3);
    for line in rows(plane, stride, height) {
        for sample in line[..width * 6].chunks_exact(2) {
            let value = u16::from_le_bytes([sample[0], sample[1]]) as u32;
            samples.push(((value.min(maximum) * 65535 + maximum / 2) / maximum) as u16);
        }
    }
    samples
}

pub fn decode_container(bytes: &[u8]) -> Result<Decoded, String> {
    let lib = library()?;
    let context = ContextGuard(lib, unsafe { (lib.context_alloc)() });
    if context.1.is_null() {
        return Err("libheif could not allocate a context".to_string());
    }
    check(
        unsafe {
            (lib.read_from_memory)(
                context.1,
                bytes.as_ptr().cast(),
                bytes.len(),
                std::ptr::null(),
            )
        },
        "read",
    )?;
    let mut raw_handle: Handle = std::ptr::null_mut();
    check(
        unsafe { (lib.primary_handle)(context.1, &mut raw_handle) },
        "primary image",
    )?;
    let handle = HandleGuard(lib, raw_handle);
    let deep = unsafe { (lib.handle_luma_bits)(handle.1) } > 8;
    let colour = source_colour(lib, &handle)?;

    let mut raw_picture: Picture = std::ptr::null_mut();
    let chroma = if deep {
        CHROMA_INTERLEAVED_RRGGBB_LE
    } else {
        CHROMA_INTERLEAVED_RGB
    };
    check(
        unsafe {
            (lib.decode_image)(
                handle.1,
                &mut raw_picture,
                COLORSPACE_RGB,
                chroma,
                std::ptr::null(),
            )
        },
        "decode",
    )?;
    let picture = PictureGuard(lib, raw_picture);

    let width = unsafe { (lib.image_width)(picture.1, CHANNEL_INTERLEAVED) };
    let height = unsafe { (lib.image_height)(picture.1, CHANNEL_INTERLEAVED) };
    let mut stride: c_int = 0;
    let plane = unsafe { (lib.image_plane)(picture.1, CHANNEL_INTERLEAVED, &mut stride) };
    if plane.is_null() || width <= 0 || height <= 0 || stride <= 0 {
        return Err("libheif returned an empty picture".to_string());
    }
    let bit_range = unsafe { (lib.image_bit_range)(picture.1, CHANNEL_INTERLEAVED) };
    let (width, height) = (width as u32, height as u32);
    let (stride, columns, lines) = (stride as usize, width as usize, height as usize);
    let wrong_size = || "libheif returned a picture of the wrong size".to_string();
    let pixels = if deep {
        let samples = deep_samples(plane, stride, columns, lines, bit_range);
        Pixels::Rgb16(ImageBuffer::from_raw(width, height, samples).ok_or_else(wrong_size)?)
    } else {
        let samples = shallow_pixels(plane, stride, columns, lines);
        Pixels::Rgb8(RgbImage::from_raw(width, height, samples).ok_or_else(wrong_size)?)
    };
    Ok(Decoded { pixels, colour })
}
