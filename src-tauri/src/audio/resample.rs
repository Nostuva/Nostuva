pub const TARGET_SAMPLE_RATE: u32 = 48_000;

pub fn to_mono_48k(samples: &[i16], channels: u16, sample_rate: u32) -> Vec<i16> {
    let channels = channels.max(1) as usize;
    let mono: Vec<f32> = samples
        .chunks_exact(channels)
        .map(|frame| frame.iter().map(|&s| s as f32).sum::<f32>() / channels as f32)
        .collect();
    if sample_rate == TARGET_SAMPLE_RATE || mono.len() < 2 {
        return mono.into_iter().map(|s| s.round() as i16).collect();
    }

    let step = sample_rate as f64 / TARGET_SAMPLE_RATE as f64;
    let output_len = (mono.len() as f64 / step).floor() as usize;
    (0..output_len)
        .map(|index| {
            let position = index as f64 * step;
            let lower = position.floor() as usize;
            let upper = (lower + 1).min(mono.len() - 1);
            let fraction = (position - lower as f64) as f32;
            (mono[lower] + (mono[upper] - mono[lower]) * fraction).round() as i16
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_is_averaged_to_mono() {
        assert_eq!(to_mono_48k(&[100, 300, -50, 50], 2, 48_000), vec![200, 0]);
    }

    #[test]
    fn matching_rate_passes_through() {
        let samples: Vec<i16> = (0..480).map(|i| i as i16).collect();
        assert_eq!(to_mono_48k(&samples, 1, 48_000), samples);
    }

    #[test]
    fn resampling_preserves_duration() {
        let one_second = vec![1000_i16; 44_100];
        assert_eq!(to_mono_48k(&one_second, 1, 44_100).len(), 48_000);
        let one_second = vec![1000_i16; 96_000];
        assert_eq!(to_mono_48k(&one_second, 1, 96_000).len(), 48_000);
    }

    #[test]
    fn resampling_interpolates_between_samples() {
        let ramp: Vec<i16> = (0..4410).map(|i| (i * 2) as i16).collect();
        let out = to_mono_48k(&ramp, 1, 44_100);
        let expected = (out.len() / 2) as f64 * (44_100.0 / 48_000.0) * 2.0;
        assert!((out[out.len() / 2] as f64 - expected).abs() < 2.0);
    }
}
