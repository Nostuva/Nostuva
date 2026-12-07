#[cfg(voice_recording)]
pub mod commands;
#[cfg(voice_recording)]
pub mod session;
#[cfg(voice_recording)]
pub mod waveform;

#[cfg(audio_capture)]
mod desktop;
#[cfg(audio_capture)]
mod encoder;
#[cfg(audio_capture)]
pub mod playback;
#[cfg(audio_capture)]
mod resample;
#[cfg(audio_capture)]
mod source;
#[cfg(audio_capture)]
use desktop as platform;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as platform;

#[cfg(voice_recording)]
pub use commands::cancel_sealed_recording;
#[cfg(voice_recording)]
pub use session::RecordingManagedState;

#[cfg(not(voice_recording))]
pub mod stub;

#[cfg(not(voice_recording))]
pub use stub::{cancel_sealed_recording, RecordingManagedState};
