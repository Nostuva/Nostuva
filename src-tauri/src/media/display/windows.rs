use super::{Decoded, Pixels, SourceColour};
use image::RgbImage;
use windows::core::{Interface, GUID};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat24bppRGB, IWICBitmapFrameDecode, IWICBitmapSource,
    IWICColorContext, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom,
    WICColorContextProfile, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

pub const WEBVIEW_LACKS_AVIF: bool = false;

const BYTES_PER_PIXEL: usize = 3;

fn wic_error(step: &str, error: windows::core::Error) -> String {
    format!(
        "Windows Imaging Component {step} failed: {error} (HEIC needs the HEIF Image Extensions and HEVC Video Extensions from the Microsoft Store)"
    )
}

fn embedded_profile(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
) -> Option<Vec<u8>> {
    let mut count = 0u32;
    unsafe { frame.GetColorContexts(&mut [], &mut count).ok()? };
    if count == 0 {
        return None;
    }
    let contexts: Vec<IWICColorContext> = (0..count)
        .map(|_| unsafe { factory.CreateColorContext() })
        .collect::<Result<_, _>>()
        .ok()?;
    let mut slots: Vec<Option<IWICColorContext>> = contexts.into_iter().map(Some).collect();
    let mut filled = 0u32;
    unsafe { frame.GetColorContexts(&mut slots, &mut filled).ok()? };
    slots.into_iter().flatten().find_map(|context| unsafe {
        if context.GetType().ok()? != WICColorContextProfile {
            return None;
        }
        let mut size = 0u32;
        context.GetProfileBytes(&mut [], &mut size).ok()?;
        let mut profile = vec![0u8; size as usize];
        context.GetProfileBytes(&mut profile, &mut size).ok()?;
        Some(profile)
    })
}

pub fn decode_container(bytes: &[u8]) -> Result<Decoded, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| wic_error("start", e))?;
        let stream = factory.CreateStream().map_err(|e| wic_error("stream", e))?;
        stream
            .InitializeFromMemory(bytes)
            .map_err(|e| wic_error("stream", e))?;
        let decoder = factory
            .CreateDecoderFromStream(
                &stream,
                std::ptr::null::<GUID>(),
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|e| wic_error("decoder", e))?;
        let frame = decoder.GetFrame(0).map_err(|e| wic_error("frame", e))?;
        let colour =
            embedded_profile(&factory, &frame).map_or(SourceColour::Srgb, SourceColour::Icc);

        let converter = factory
            .CreateFormatConverter()
            .map_err(|e| wic_error("converter", e))?;
        let source: IWICBitmapSource = frame.cast().map_err(|e| wic_error("source", e))?;
        converter
            .Initialize(
                &source,
                &GUID_WICPixelFormat24bppRGB,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|e| wic_error("conversion", e))?;
        let (mut width, mut height) = (0u32, 0u32);
        converter
            .GetSize(&mut width, &mut height)
            .map_err(|e| wic_error("size", e))?;
        let stride = width as usize * BYTES_PER_PIXEL;
        let mut pixels = vec![0u8; stride * height as usize];
        converter
            .CopyPixels(std::ptr::null(), stride as u32, &mut pixels)
            .map_err(|e| wic_error("pixels", e))?;
        let image = RgbImage::from_raw(width, height, pixels)
            .ok_or_else(|| "WIC returned a picture of the wrong size".to_string())?;
        Ok(Decoded {
            pixels: Pixels::Rgb8(image),
            colour,
        })
    }
}
