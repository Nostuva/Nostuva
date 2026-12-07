use std::ops::Deref;
use zeroize::Zeroize;

pub(crate) struct EphemeralPixels(pub image::DynamicImage);

impl Deref for EphemeralPixels {
    type Target = image::DynamicImage;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for EphemeralPixels {
    fn drop(&mut self) {
        match &mut self.0 {
            image::DynamicImage::ImageLuma8(image) => image.as_flat_samples_mut().samples.zeroize(),
            image::DynamicImage::ImageLumaA8(image) => {
                image.as_flat_samples_mut().samples.zeroize()
            }
            image::DynamicImage::ImageRgb8(image) => image.as_flat_samples_mut().samples.zeroize(),
            image::DynamicImage::ImageRgba8(image) => image.as_flat_samples_mut().samples.zeroize(),
            image::DynamicImage::ImageLuma16(image) => {
                image.as_flat_samples_mut().samples.zeroize()
            }
            image::DynamicImage::ImageLumaA16(image) => {
                image.as_flat_samples_mut().samples.zeroize()
            }
            image::DynamicImage::ImageRgb16(image) => image.as_flat_samples_mut().samples.zeroize(),
            image::DynamicImage::ImageRgba16(image) => {
                image.as_flat_samples_mut().samples.zeroize()
            }
            image::DynamicImage::ImageRgb32F(image) => {
                image.as_flat_samples_mut().samples.zeroize()
            }
            image::DynamicImage::ImageRgba32F(image) => {
                image.as_flat_samples_mut().samples.zeroize()
            }
            _ => {}
        }
    }
}
