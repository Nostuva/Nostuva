use std::sync::Arc;

pub struct RadioHold {
    release: Option<Box<dyn FnOnce() + Send>>,
}

impl RadioHold {
    pub fn none() -> Self {
        Self { release: None }
    }

    #[cfg(any(target_os = "android", test))]
    pub fn releasing(release: impl FnOnce() + Send + 'static) -> Self {
        Self {
            release: Some(Box::new(release)),
        }
    }
}

impl Drop for RadioHold {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            release();
        }
    }
}

pub trait DiscoveryRadio: Send + Sync {
    fn hold(&self) -> Result<RadioHold, String>;
}

pub struct NoRadioHold;

impl DiscoveryRadio for NoRadioHold {
    fn hold(&self) -> Result<RadioHold, String> {
        Ok(RadioHold::none())
    }
}

#[cfg(target_os = "android")]
pub fn platform_radio() -> Arc<dyn DiscoveryRadio> {
    Arc::new(super::android_multicast::AndroidMulticast)
}

#[cfg(not(target_os = "android"))]
pub fn platform_radio() -> Arc<dyn DiscoveryRadio> {
    Arc::new(NoRadioHold)
}

#[cfg(target_os = "android")]
pub fn check_platform_ready() -> Result<(), String> {
    crate::android_jni::verify_shared_jni_context()
}

#[cfg(not(target_os = "android"))]
pub fn check_platform_ready() -> Result<(), String> {
    Ok(())
}
